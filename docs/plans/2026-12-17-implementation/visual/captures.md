# Visual captures: December 2026 release

This records every before/after pair taken for the surfaces in `change-list.md`. Paths are under
`/Users/ahmedhoranieh/Documents/projects/urbudget/reports/release-2026-12/`, a git-ignored folder:
the reference ("before") captures are in `reference/<platform>/`, these runs' ("after") are in
`after/<platform>/`.

A note says **Rendered** only when its capture was looked at. A row in another condition that has no note of its own says "Captured in this condition" and repeats the light capture's note; some of those were looked at on contact sheets, many to a sheet, and the rest weren't looked at one by one. When a scene
couldn't be rendered, its row says **not rendered** and why, and it is also listed under
"Outstanding visual checks". None of those rows counts as captured.

## How these were taken

**Builds**

| Platform | Commit | Build | Device |
|---|---|---|---|
| Desktop, release set | `6c7e21a6` (lead/merge: 06 wave 2, storage and sync, help, the Reimburse redesign, review 2 fixes and the V-record-wait fix) | debug Tauri binary built at that commit, Vite on 127.0.0.1:1420 with a QA hook | a 1360×900 window at 2× (2720×1800), macOS |
| Desktop, reference set | `86e575a4` (the same merges before review 2 and V-record-wait). The reference seed has no loan plan, so V-record-wait doesn't touch it. | the same, built at that commit | the same |
| iPhone | `07624262` (lead/merge with the phone Reimburse sheets) | Debug simulator build | `UrBudget-visual-iPhone` (iPhone 17, iOS 27), status bar at 9:41 |
| iPad | `07624262` | the same build | `UrBudget-visual-iPad` (iPad Pro 13-inch, iOS 27) |
| Android | `6c7e21a6` (no Android changes since `07624262`; it carries the review 2 engine fixes) | debug APK, `-PdebugSuffix=.visual` (`app.urbudget.visual`) | `urbudget_phone` emulator (1080×2400, 420 dpi); wide = `wm size 2208x1840` |

An earlier pass of the phones on `92ea8336`, from before those merges, was replaced in full. Desktop release captures taken before `6c7e21a6` were replaced too: every release-seed budget has the Auto Loan's held transfer, which kept the old desktop re-posting (V-record-wait).

**Data**
- Synthetic only, from `scripts/screenshots/release-seed.mjs`:
  - **`reference`** is the reference captures' own budget (`ios-seeds/refs-*.json`, byte-equal);
  - **`release`** adds a record for every new surface. That covers:
    - subcategories, including an archived one;
    - a split potluck receipt with a reimbursement by child;
    - imported payees that the rules would change;
    - payee defaults, among them a pair and one naming an archived child;
    - Snacks to delete;
    - a phone bill due yesterday;
    - three loans with plans: the Auto Loan missed its October charge and has an open transfer; Student Loan is monthly with a schedule; the Personal Loan missed last month and is funded with Student Loan from one shared category;
    - forecast treatments, and reconciled-entry protection on Everyday Checking.
- Each has an English and an Arabic version.
- Bank statements are `statement-*.csv` and `loan-statement-*.csv`.
- **Dates:**
  - The reference set runs on the reference's dates: the Android emulator clock is 15 Dec 2026, as when the reference was taken. The iPhone and desktop take the seed's own dates.
  - The release set runs on 17 Dec 2026.
  - Automatic schedule entry is off on the phones for the release set, so Due now and the late installments stay visible. Desktop always enters due schedules when a budget opens.
- **Isolation:**
  - Desktop runs on a scratch data folder with `URBUDGET_API=http://127.0.0.1:9`, so nothing syncs.
  - The phones run in their own simulators and a suffixed test copy.

**Conditions** (the file-name suffix is in brackets)

| Condition | Suffix | Desktop | iPhone and iPad | Android |
|---|---|---|---|---|
| Light | none | yes | yes | yes |
| Dark | `-dark` | yes | yes | yes |
| Arabic, right to left | `-ar` | app language Arabic, Arabic seed | `-AppleLanguages (ar)`, Arabic seed | per-app locale ar, Arabic seed |
| Large text | `-large` | CSS zoom 1.25 (the app's sizes are px, so a root font size would change nothing) | Accessibility XL | font scale 1.3 |
| Larger text | `-large2` | — | — | font scale 2.0 |
| Amounts hidden | `-hidden` | the app's Hide amounts | Hide amounts | Hide amounts |
| Wide | `-wide` | the maximized window | iPad captures are in `after/ipad/` | 2208×1840 |

- Narrow desktop windows aren't captured: the window's minimum is 1000 px and the QA hook has no permission to resize below it.
- **Changing surfaces** (loans, edit review, Learn) were taken in light only (some also wide), and are marked for re-capture after their owner's work settles.

**Rerun**
```
node scripts/screenshots/release-seed.mjs json --lang en --variant release --out <seeds>   # and ar, reference
node scripts/screenshots/visual-desktop.mjs --seeds <seeds> --out <after>/desktop [--set reference|release] [--conditions …] [--only …]
node scripts/screenshots/visual-ios.mjs --device <udid> --seeds <seeds> --out <after>/ios --app <UrBudget.app> [--ipad] [--set …] [--conditions …]
node scripts/screenshots/visual-android.mjs --serial <emulator> --pkg app.urbudget.visual --out <after>/android [--set …] [--conditions …]
```
The iPhone driver is the UI-test bundle in `scripts/screenshots/ios-driver/`. Its plan JSON is passed in `TEST_RUNNER_VISUAL_PLAN`.

## Counts

| Platform | Surfaces captured | Images | Scenes that failed | Reference captures not re-captured |
|---|---|---|---|---|
| desktop | 91 | 213 | 0 | none |
| ios | 102 | 229 | 3 | widgets-arabic-large, widgets-arabic-more-large, widgets-dark-large, widgets-dark-more-large, widgets-light-large, widgets-light-more, widgets-light-more-large, widgets-light-small-medium, widgets-no-amounts-large, widgets-no-amounts-more-large |
| ipad | 45 | 93 | 0 | none |
| android | 88 | 118 | 14 | report-spending-drill, sms-review-editor, sms-review-rows |

## What the captures show that may need fixing

These are observations from the captures, not fixes. Each names the capture that shows it.

1. **New strings show in English in the Arabic captures (expected until the translation pass).** The tracker lists the catalog test failures as expected. At `6c7e21a6` desktop's `catalog.test.ts` reports 455 untranslated strings in each of the 13 languages. The Arabic captures should be re-taken after that pass. What shows in them now:
   - desktop: the sidebar's "Credit" section, the register's "Views", the payee page's "Default subcategory", "No subcategory" and "Needs updating: … can't be chosen any more…", the rule editor's "Rule subcategory" (`after/desktop/payee-needs-updating-ar.png`, `payee-rule-child-ar.png`, `category-picker-children-ar.png`);
   - iPhone/iPad: `%lld loans`, `%lld payee defaults` and `Show/Hide subcategories of %@` have no `Localizable.xcstrings` entry, so English also reads "It has 5 transactions, 1 loans" (`after/ios/category-delete.png`), and VoiceOver reads the expand control in English in every language;
   - iPhone/iPad: the Forecast treatment explanations in `CategorySheet.swift` ("Automatic counts it as…", "Kept as %@, but not used now…" and seven more) have no entry, so the Arabic target editor shows them in English (`after/ipad/target-forecast-treatment-ar.png`).
2. **Delete category, Before and after month (iPhone, iPad, Android).** The table is headed "January" (iPhone, iPad) and "January 2027" (Android) on 17 December. Desktop's table has no month (`after/ios/category-delete.png`, `after/android/category-delete-replacement.png`, `after/desktop/category-delete.png`).
3. **Close account question ends with a bare "Loans: 3"** on iPhone and desktop. The rest of the dialog is in sentences (`after/ios/account-impact-confirm.png`, `after/desktop/account-impact-confirm.png`).
4. **Android register: split chips shrink to "…" "…" "+1"** on the potluck rows when filtered to Groceries › Produce. In the full register they read "Grocerie… Grocerie… +1" (`after/android/register-child-filter.png`, `register-paths.png`).
5. **The Auto Loan's payoff month moved from Feb 2029 to Mar 2029** on the unchanged reference seed. iPhone, Android and desktop agree. Check it's intended (`after/*/loan-register-header.png` against the reference).
6. **Desktop: Record payment and Payoff planner did nothing while the budget's totals were worked out (V-record-wait).** Fixed in `6c7e21a6` (a posting loop over a held loan transfer); the desktop release set was re-taken on it, and the planner and Record payment scenes open at once.
7. **(Withdrawn.)** An earlier draft said desktop's Payees page leaves out payees with no transactions. It doesn't: `payeeIndex` lists every saved payee. The page draws only the rows in view, and Warehouse Club (no transactions) sorts last, so the scene has to search for it first.
8. **Desktop, delete category, keep as a subcategory:** the checkbox sits on its own line above its label (`after/desktop/category-delete-keep.png`).
9. **iPhone, edit review:** the upgrade review's navigation title is cut to "Upgrad…" (`after/ios/edit-review-upgrade.png`).
10. **Forecast lists planned loan transfers as "No payee"** in Coming up, on iPhone, iPad and desktop (`after/ios/forecast-due-now.png`, `after/ipad/forecast-planned-loan-row.png`, `after/desktop/forecast-due-now.png`). The Personal Loan's planned payment, which shows no account, is named ("Personal Loan · planned loan payment"); the two that pay from Everyday Checking read "No payee". A transfer to the loan account would read better as its account ("To Auto Loan").
11. **Loan review lists a future transfer as not recorded.** On 17 December the Auto Loan's Needs a look says "The transfer due 01/05/2027 hasn't been recorded yet" next to the overdue 12/05/2026 one (`after/ios/loan-details-planner.png`, `after/desktop/loan-header.png`, `after/android/loan-issues.png`). Check whether a transfer not yet due should be listed.
12. **iPhone, largest accessibility text: account rows cut their names to a letter or two.** In Accounts, Everyday Checking and High-Yield Savings read "Ev / e… / C…" and "Hi / g… / Sa…" while the balance keeps its full width (`after/ios/accounts-list-rules-large.png`). In Pay Rewards Card, "What's set aside" breaks inside words ("What' / s set / aside", "Re- / wards Card") (`after/ios/card-payment-sources-large.png`). The reference has no large-text captures to compare against, so whether these are new isn't known.
13. **iPhone, amounts hidden: some editable amounts still show.** The split lines in Edit transaction show 27.00, 15.00 and 6.00 while the total reads "•••" (`after/ios/editor-split-children-hidden.png`). Edit account shows the opening balance 3200.00 (`after/ios/account-protection-switch-hidden.png`). This may be intended for fields being edited; check it.

## Outstanding visual checks

None of these is captured. Each says why, and what would capture it.

**Can't be rendered with synthetic data and no outside services**

| Surface | Platform | Why | What would capture it |
|---|---|---|---|
| Sync conflict review | all | Needs two devices changing one budget through a sync server; the capture setup has no sync (`URBUDGET_API=http://127.0.0.1:9`, no account). | A local `wrangler dev` server and two signed-in test copies. |
| Library "update required" (a budget from a newer app) | all | Needs a budget written by a newer app version or a cloud copy in a newer format. The desktop scene was dropped; its earlier capture was the library list. | A fixture budget with a newer schema in the scratch library. |
| Old-sync budget variant | all | Needs a budget from the pre-v2 sync. | As above. |
| YNAB import, SimpleFIN and Interactive Brokers connections | all | Need outside accounts or files from those services. | Their sandbox accounts. |
| Assistant surfaces, Android bank texts review (`sms-review`, `sms-review-rows`, `sms-review-editor`, `sms-row-subcategory-chips`, `sms-editor-subcategory-picker`) | Android (assistant: all) | Need a connected assistant and, on Android, SMS access. The test copy has neither, and the reference was taken on a configured device. | A test assistant account; real self-sent texts (adb-inserted ones aren't seen). |
| Android bank file picker | Android | The system document picker belongs to another app; the scenes open the review from a pushed file instead. | — |
| Privacy cover (app switcher) and the reveal-amount control | iPhone, Android | Not scripted in this pass: the cover shows only while the app sits in the app switcher, and the reveal control needs a press-and-hold mid-capture. The hidden-amounts condition is captured. | A scene for each. |
| Loan installment waivers and allocation records | all | No UI of their own: they show through the loan review and payment lines, which are captured. | — |
| Widgets (`widgets-*` in `reference/ios`) | iPhone | `-WidgetSample` lacks the new fields (subcategories, loans), so the gallery would show old data. | A widget sample update. |
| Narrow desktop window | desktop | The window's minimum is 1000 px and the QA hook can't resize below it. | — |

**Rendered, but not the state the row needs**

## Captures

One row per surface and condition. Reference paths are given where the reference has that surface; "—" means the surface is new.

### Desktop (1360×900 window, 2× captures)

| Surface | Condition | Reference | After | Notes |
|---|---|---|---|---|
| account-balance-mode | light | — | `after/desktop/account-balance-mode.png` | Captured; not reviewed one by one. |
| account-balance-mode | dark | — | `after/desktop/account-balance-mode-dark.png` | Captured; not reviewed one by one. |
| account-balance-mode | Arabic | — | `after/desktop/account-balance-mode-ar.png` | Captured; not reviewed one by one. |
| account-balance-mode | large text | — | `after/desktop/account-balance-mode-large.png` | Captured; not reviewed one by one. |
| account-balance-mode | amounts hidden | — | `after/desktop/account-balance-mode-hidden.png` | Captured; not reviewed one by one. |
| account-create | light | `reference/desktop/account-create.png` | `after/desktop/account-create.png` | Captured; not reviewed one by one. |
| account-impact-confirm | light | — | `after/desktop/account-impact-confirm.png` | Rendered: "Close Everyday Checking?" names the scheduled transactions that stay, then a bare "Loans: 3" line, as on iPhone. |
| account-impact-confirm | dark | — | `after/desktop/account-impact-confirm-dark.png` | Captured in this condition; the note on the light capture: Rendered: "Close Everyday Checking?" names the scheduled transactions that stay, then a bare "Loans: 3" line, as on iPhone. |
| account-impact-confirm | Arabic | — | `after/desktop/account-impact-confirm-ar.png` | Captured in this condition; the note on the light capture: Rendered: "Close Everyday Checking?" names the scheduled transactions that stay, then a bare "Loans: 3" line, as on iPhone. |
| account-impact-confirm | large text | — | `after/desktop/account-impact-confirm-large.png` | Captured in this condition; the note on the light capture: Rendered: "Close Everyday Checking?" names the scheduled transactions that stay, then a bare "Loans: 3" line, as on iPhone. |
| account-impact-confirm | amounts hidden | — | `after/desktop/account-impact-confirm-hidden.png` | Captured in this condition; the note on the light capture: Rendered: "Close Everyday Checking?" names the scheduled transactions that stay, then a bare "Loans: 3" line, as on iPhone. |
| account-protection-switch | light | — | `after/desktop/account-protection-switch.png` | Captured; not reviewed one by one. |
| account-protection-switch | dark | — | `after/desktop/account-protection-switch-dark.png` | Captured; not reviewed one by one. |
| account-protection-switch | Arabic | — | `after/desktop/account-protection-switch-ar.png` | Captured; not reviewed one by one. |
| account-protection-switch | large text | — | `after/desktop/account-protection-switch-large.png` | Captured; not reviewed one by one. |
| account-protection-switch | amounts hidden | — | `after/desktop/account-protection-switch-hidden.png` | Captured; not reviewed one by one. |
| activity-by-child | light | — | `after/desktop/activity-by-child.png` | Captured; not reviewed one by one. |
| activity-by-child | dark | — | `after/desktop/activity-by-child-dark.png` | Captured; not reviewed one by one. |
| activity-by-child | Arabic | — | `after/desktop/activity-by-child-ar.png` | Captured; not reviewed one by one. |
| activity-by-child | large text | — | `after/desktop/activity-by-child-large.png` | Captured; not reviewed one by one. |
| activity-by-child | amounts hidden | — | `after/desktop/activity-by-child-hidden.png` | Captured; not reviewed one by one. |
| activity-by-child | wide | — | `after/desktop/activity-by-child-wide.png` | Captured; not reviewed one by one. |
| activity-popover | light | `reference/desktop/activity-popover.png` | `after/desktop/activity-popover.png` | Captured; not reviewed one by one. |
| balance-sheet-loans | light | — | `after/desktop/balance-sheet-loans.png` | Rendered: What you owe: Credit cards $2,050.85 and Loans $24,643.92 (92.3%); the statement's Loans row $26,200.00 → $24,643.92. **Re-capture after 06 wave 2.** |
| bank-import-page | light | `reference/desktop/bank-import-page.png` | `after/desktop/bank-import-page.png` | Captured; not reviewed one by one. |
| bank-import-review | light | `reference/desktop/bank-import-review.png` | `after/desktop/bank-import-review.png` | Captured; not reviewed one by one. |
| bank-review-statement-note | light | — | `after/desktop/bank-review-statement-note.png` | Captured; not reviewed one by one. **Re-capture after 06 wave 2.** |
| bank-review-suggestion | light | — | `after/desktop/bank-review-suggestion.png` | Captured; not reviewed one by one. |
| bank-review-suggestion | dark | — | `after/desktop/bank-review-suggestion-dark.png` | Captured; not reviewed one by one. |
| bank-review-suggestion | Arabic | — | `after/desktop/bank-review-suggestion-ar.png` | Captured; not reviewed one by one. |
| bank-review-suggestion | large text | — | `after/desktop/bank-review-suggestion-large.png` | Captured; not reviewed one by one. |
| bank-review-suggestion | amounts hidden | — | `after/desktop/bank-review-suggestion-hidden.png` | Captured; not reviewed one by one. |
| budget-overview | light | — | `after/desktop/budget-overview.png` | Rendered: the "Last month's overspending" notice (November ended $3.50 overspent), "2 transactions need a category… Review", Uncategorized −$28.55 marked Needs a category, Student & Personal Loans "$230.00 more needed…", and Quick assign. |
| budget-overview | dark | — | `after/desktop/budget-overview-dark.png` | Captured in this condition; the note on the light capture: Rendered: the "Last month's overspending" notice (November ended $3.50 overspent), "2 transactions need a category… Review", Uncategorized −$28.55 marked Needs a category, Student & Personal Loans "$230.00 more needed…", and Quick assign. |
| budget-overview | Arabic | — | `after/desktop/budget-overview-ar.png` | Captured in this condition; the note on the light capture: Rendered: the "Last month's overspending" notice (November ended $3.50 overspent), "2 transactions need a category… Review", Uncategorized −$28.55 marked Needs a category, Student & Personal Loans "$230.00 more needed…", and Quick assign. |
| budget-overview | large text | — | `after/desktop/budget-overview-large.png` | Captured in this condition; the note on the light capture: Rendered: the "Last month's overspending" notice (November ended $3.50 overspent), "2 transactions need a category… Review", Uncategorized −$28.55 marked Needs a category, Student & Personal Loans "$230.00 more needed…", and Quick assign. |
| budget-overview | amounts hidden | — | `after/desktop/budget-overview-hidden.png` | Captured in this condition; the note on the light capture: Rendered: the "Last month's overspending" notice (November ended $3.50 overspent), "2 transactions need a category… Review", Uncategorized −$28.55 marked Needs a category, Student & Personal Loans "$230.00 more needed…", and Quick assign. |
| budget-overview | wide | — | `after/desktop/budget-overview-wide.png` | Captured in this condition; the note on the light capture: Rendered: the "Last month's overspending" notice (November ended $3.50 overspent), "2 transactions need a category… Review", Uncategorized −$28.55 marked Needs a category, Student & Personal Loans "$230.00 more needed…", and Quick assign. |
| budget-page | light | `reference/desktop/budget-page.png` | `after/desktop/budget-page.png` | Captured; not reviewed one by one. |
| budget-underfunded-tab | light | `reference/desktop/budget-underfunded-tab.png` | `after/desktop/budget-underfunded-tab.png` | Captured; not reviewed one by one. |
| bulk-categorize-children | light | — | `after/desktop/bulk-categorize-children.png` | Rendered: two rows selected and the bulk Categorize field opened ("Choose a category"). The capture shows the closed field, not its child list. **Outstanding:** open the list. |
| bulk-categorize-children | dark | — | `after/desktop/bulk-categorize-children-dark.png` | Captured in this condition; the note on the light capture: Rendered: two rows selected and the bulk Categorize field opened ("Choose a category"). The capture shows the closed field, not its child list. **Outstanding:** open the list. |
| bulk-categorize-children | Arabic | — | `after/desktop/bulk-categorize-children-ar.png` | Captured in this condition; the note on the light capture: Rendered: two rows selected and the bulk Categorize field opened ("Choose a category"). The capture shows the closed field, not its child list. **Outstanding:** open the list. |
| bulk-categorize-children | large text | — | `after/desktop/bulk-categorize-children-large.png` | Captured in this condition; the note on the light capture: Rendered: two rows selected and the bulk Categorize field opened ("Choose a category"). The capture shows the closed field, not its child list. **Outstanding:** open the list. |
| bulk-categorize-children | amounts hidden | — | `after/desktop/bulk-categorize-children-hidden.png` | Captured in this condition; the note on the light capture: Rendered: two rows selected and the bulk Categorize field opened ("Choose a category"). The capture shows the closed field, not its child list. **Outstanding:** open the list. |
| card-payment | light | `reference/desktop/card-payment.png` | `after/desktop/card-payment.png` | Captured; not reviewed one by one. |
| card-payment-sources | light | — | `after/desktop/card-payment-sources.png` | Rendered: Pay Rewards Card: Owed $1,570.85, Set aside $1,542.30, and What's set aside / The whole balance / Another amount. |
| card-payment-sources | dark | — | `after/desktop/card-payment-sources-dark.png` | Captured in this condition; the note on the light capture: Rendered: Pay Rewards Card: Owed $1,570.85, Set aside $1,542.30, and What's set aside / The whole balance / Another amount. |
| card-payment-sources | Arabic | — | `after/desktop/card-payment-sources-ar.png` | Captured in this condition; the note on the light capture: Rendered: Pay Rewards Card: Owed $1,570.85, Set aside $1,542.30, and What's set aside / The whole balance / Another amount. |
| card-payment-sources | large text | — | `after/desktop/card-payment-sources-large.png` | Captured in this condition; the note on the light capture: Rendered: Pay Rewards Card: Owed $1,570.85, Set aside $1,542.30, and What's set aside / The whole balance / Another amount. |
| card-payment-sources | amounts hidden | — | `after/desktop/card-payment-sources-hidden.png` | Captured in this condition; the note on the light capture: Rendered: Pay Rewards Card: Owed $1,570.85, Set aside $1,542.30, and What's set aside / The whole balance / Another amount. |
| category-context-menu | light | `reference/desktop/category-context-menu.png` | `after/desktop/category-context-menu.png` | Captured; not reviewed one by one. |
| category-delete | light | `reference/desktop/category-delete.png` | `after/desktop/category-delete.png` | Rendered. The new delete dialog: "It has 17 transactions, 2 rules, its assigned money", a Move-to choice (Unassigned) and a Before/After table with no month in its heading. The reference was the old one-line confirmation. |
| category-delete-keep | light | — | `after/desktop/category-delete-keep.png` | Rendered: Groceries chosen in the destination combobox; "Keep Snacks as a subcategory of Groceries" turned on, with Subcategory name Snacks and "2 lines get the subcategory"; the table adds a Groceries row ($337.00 → $339.25). The checkbox sits on its own line above its label inside the bordered box. |
| category-delete-keep | Arabic | — | `after/desktop/category-delete-keep-ar.png` | Captured in this condition; the note on the light capture: Rendered: Groceries chosen in the destination combobox; "Keep Snacks as a subcategory of Groceries" turned on, with Subcategory name Snacks and "2 lines get the subcategory"; the table adds a Groceries row ($337.00 → $339.25). The checkbox sits on its own line above its label inside the bordered box. |
| category-delete-replacement | light | — | `after/desktop/category-delete-replacement.png` | Captured; not reviewed one by one. |
| category-delete-replacement | dark | — | `after/desktop/category-delete-replacement-dark.png` | Captured; not reviewed one by one. |
| category-delete-replacement | Arabic | — | `after/desktop/category-delete-replacement-ar.png` | Captured; not reviewed one by one. |
| category-delete-replacement | large text | — | `after/desktop/category-delete-replacement-large.png` | Captured; not reviewed one by one. |
| category-delete-replacement | amounts hidden | — | `after/desktop/category-delete-replacement-hidden.png` | Captured; not reviewed one by one. |
| category-inspector | light | `reference/desktop/category-inspector.png` | `after/desktop/category-inspector.png` | Captured; not reviewed one by one. |
| category-inspector | dark | `reference/desktop/category-inspector-dark.png` | `after/desktop/category-inspector-dark.png` | Captured; not reviewed one by one. |
| category-inspector | Arabic | `reference/desktop/category-inspector-ar.png` | `after/desktop/category-inspector-ar.png` | Captured; not reviewed one by one. |
| category-picker | light | `reference/desktop/category-picker.png` | `after/desktop/category-picker.png` | Captured; not reviewed one by one. |
| category-picker-children | light | — | `after/desktop/category-picker-children.png` | Rendered: the register's add row with the category list open and Groceries expanded to Produce, Pantry staples, Household supplies and the long Organic… name. |
| category-picker-children | dark | — | `after/desktop/category-picker-children-dark.png` | Captured in this condition; the note on the light capture: Rendered: the register's add row with the category list open and Groceries expanded to Produce, Pantry staples, Household supplies and the long Organic… name. |
| category-picker-children | Arabic | — | `after/desktop/category-picker-children-ar.png` | Rendered: the same in Arabic with المقاضي expanded. |
| category-picker-children | large text | — | `after/desktop/category-picker-children-large.png` | Captured in this condition; the note on the light capture: Rendered: the register's add row with the category list open and Groceries expanded to Produce, Pantry staples, Household supplies and the long Organic… name. |
| category-picker-children | amounts hidden | — | `after/desktop/category-picker-children-hidden.png` | Captured in this condition; the note on the light capture: Rendered: the register's add row with the category list open and Groceries expanded to Produce, Pantry staples, Household supplies and the long Organic… name. |
| category-target-editor | light | `reference/desktop/category-target-editor.png` | `after/desktop/category-target-editor.png` | Captured; not reviewed one by one. |
| edit-review-reconciled | light | — | `after/desktop/edit-review-reconciled.png` | Rendered on 6c7e21a6 (the earlier "Wait for the budget calculation…" toast is gone): "Change reconciled entries?" for deleting Shield Auto Insurance (Before 11/15/2026 · -$135.00 · Reconciled, After: Deleted), the Everyday Checking balance and cleared balance before and after, Cancel / Save the change. **Re-capture after storage and sync integration.** |
| edit-review-upgrade | light | — | `after/desktop/edit-review-upgrade.png` | Rendered: "Upgrade Family Budget?" over Edit account. It names the feature (Asking before reconciled entries change), has the blue notice to update other devices and the backup line, and Later / Upgrade this budget. **Re-capture after storage and sync integration.** |
| editor-child | light | — | `after/desktop/editor-child.png` | Rendered: the inline editor with Category "Coffee & Cafés › Espres…" (cut at the column width). |
| editor-child | dark | — | `after/desktop/editor-child-dark.png` | Captured in this condition; the note on the light capture: Rendered: the inline editor with Category "Coffee & Cafés › Espres…" (cut at the column width). |
| editor-child | Arabic | — | `after/desktop/editor-child-ar.png` | Captured in this condition; the note on the light capture: Rendered: the inline editor with Category "Coffee & Cafés › Espres…" (cut at the column width). |
| editor-child | large text | — | `after/desktop/editor-child-large.png` | Captured in this condition; the note on the light capture: Rendered: the inline editor with Category "Coffee & Cafés › Espres…" (cut at the column width). |
| editor-child | amounts hidden | — | `after/desktop/editor-child-hidden.png` | Captured in this condition; the note on the light capture: Rendered: the inline editor with Category "Coffee & Cafés › Espres…" (cut at the column width). |
| editor-split-children | light | — | `after/desktop/editor-split-children.png` | Rendered: the inline split editor with three child lines (Groceries › Produce, › Pantry stapl…, › Household s…); the child names are cut by the select width. |
| editor-split-children | dark | — | `after/desktop/editor-split-children-dark.png` | Captured in this condition; the note on the light capture: Rendered: the inline split editor with three child lines (Groceries › Produce, › Pantry stapl…, › Household s…); the child names are cut by the select width. |
| editor-split-children | Arabic | — | `after/desktop/editor-split-children-ar.png` | Captured in this condition; the note on the light capture: Rendered: the inline split editor with three child lines (Groceries › Produce, › Pantry stapl…, › Household s…); the child names are cut by the select width. |
| editor-split-children | large text | — | `after/desktop/editor-split-children-large.png` | Captured in this condition; the note on the light capture: Rendered: the inline split editor with three child lines (Groceries › Produce, › Pantry stapl…, › Household s…); the child names are cut by the select width. |
| editor-split-children | amounts hidden | — | `after/desktop/editor-split-children-hidden.png` | Captured in this condition; the note on the light capture: Rendered: the inline split editor with three child lines (Groceries › Produce, › Pantry stapl…, › Household s…); the child names are cut by the select width. |
| forecast-due-now | light | — | `after/desktop/forecast-due-now.png` | Rendered: Due now: Personal Loan (due 11/28/2026) and Car Payment (due 12/05/2026), each "Counted on 12/18/2026". Coming up lists the planned loan transfers as **"No payee"** (12/18 Car Payment -$320.00, 12/20 Student & P… -$250.00). **Re-capture after 06 wave 2.** |
| forecast-planned-loan-row | light | — | `after/desktop/forecast-planned-loan-row.png` | Rendered: Forecast: Today $27,238.40, Lowest point $25,519.53 on 01/03/2027, In 6 months $35,469.27, and the Balance ahead chart. **Re-capture after 06 wave 2.** |
| learn-exact-examples | amounts hidden | — | `after/desktop/learn-exact-examples-hidden.png` | Captured; not reviewed one by one. **Re-capture after the help agent.** |
| loan-category-section | light | — | `after/desktop/loan-category-section.png` | Rendered on 6c7e21a6: the Car Payment inspector with Loan plan $320.00 (Target 100% funded), Minimum payment, Upcoming this month, "A minimum payment is past due…", and Pays Auto Loan (Still owed $8,083.45, Paid off Feb 2029, "Late: $320.00 was due 12/05/2026") with Record payment, Open planner and Edit plan. **Re-capture after 06 wave 2.** |
| loan-compare | light | — | `after/desktop/loan-compare.png` | Rendered: Compare debts: Each month for all of them ($655.00 minimum), Highest rate first / Smallest balance first, and the three loans in order with Open its plan. **Re-capture after 06 wave 2.** |
| loan-details | light | `reference/desktop/loan-details.png` | `after/desktop/loan-details.png` | Captured; not reviewed one by one. |
| loan-header | light | — | `after/desktop/loan-header.png` | Rendered on 6c7e21a6: Owed $8,083.45, Paid off Feb 2029, Interest to pay $526.25, "Late: $320.00 was due 12/05/2026…", the 10/05/2026 missing-interest review (Add estimate, Waive the interest ($39.53)), the transfers due 12/05/2026 and **01/05/2027** "hasn't been recorded yet" with Enter the transfer / Skip it, Record payment and Payoff planner. **Re-capture after 06 wave 2.** |
| loan-header | dark | — | `after/desktop/loan-header-dark.png` | Captured in this condition; the note on the light capture: Rendered on 6c7e21a6: Owed $8,083.45, Paid off Feb 2029, Interest to pay $526.25, "Late: $320.00 was due 12/05/2026…", the 10/05/2026 missing-interest review (Add estimate, Waive the interest ($39.53)), the transfers due 12/05/2026 and **01/05/2027** "hasn't been recorded yet" with Enter the transfer / Skip it, Record payment and Payoff planner. **Re-capture after 06 wave 2.** |
| loan-header | wide | — | `after/desktop/loan-header-wide.png` | Captured in this condition; the note on the light capture: Rendered on 6c7e21a6: Owed $8,083.45, Paid off Feb 2029, Interest to pay $526.25, "Late: $320.00 was due 12/05/2026…", the 10/05/2026 missing-interest review (Add estimate, Waive the interest ($39.53)), the transfers due 12/05/2026 and **01/05/2027** "hasn't been recorded yet" with Enter the transfer / Skip it, Record payment and Payoff planner. **Re-capture after 06 wave 2.** |
| loan-matched-amount-refused | light | — | `after/desktop/loan-matched-amount-refused.png` | Rendered: two payments recorded through Pay (the late installment, then one counted toward the next installment, which carries a loan allocation); the second's Inflow changed from 320.00 to 300.00 in the row editor. The row shows "This loan payment is matched to its loan's plan, so its amount can't change on its own. Keep its amount, or delete it and record the payment again." The header then lists the transfers due 12/05/2026, 01/05/2027 and 02/05/2027 as "hasn't been recorded yet", each with "Skip it: a payment stood in for it". **Re-capture after 06 wave 2.** |
| loan-payment | light | `reference/desktop/loan-payment.png` | `after/desktop/loan-payment.png` | Rendered: Pay Auto Loan with Owed on the loan / Monthly payment tiles, Amount, Date, From and Category. On the reference seed there's no plan, so no Counts toward. |
| loan-payment-planned | light | — | `after/desktop/loan-payment-planned.png` | Rendered: Pay Auto Loan with "Late: $320.00 was due 12/05/2026.", Counts toward (The next installment due), Of which interest and fees, and the lines "$320.00 for the installment due 12/05/2026" and "Owed after: $7,800.43". **Re-capture after 06 wave 2.** |
| loan-plan-form | light | — | `after/desktop/loan-plan-form.png` | Rendered: Edit plan: First due date, Pay (the required payment), Set the money aside in Car Payment, Pay from, Monthly transfer, "Paid off February 2029: 27 payments, the last $289.70, with $526.25 of interest", Pause transfers, Remove plan / Back / Save plan. **Re-capture after 06 wave 2.** |
| loan-planner | light | `reference/desktop/loan-planner.png` | `after/desktop/loan-planner.png` | Rendered: "No payoff plan yet… Set up payoff plan", What if, Current plan (March 2029, $515.26 interest), the chart, Payment schedule (27 payments) and Compare debts. |
| loan-planner-planned | light | — | `after/desktop/loan-planner-planned.png` | Rendered on 6c7e21a6 (the planner now opens): Your plan $320.00 a month due on the 5th, the upcoming 01/05/2027 and 02/05/2027 installments "not known yet", What if, Your plan (February 2029, 2 years 3 months, $526.25), the chart, Payment schedule (27 payments) and Compare debts. **Re-capture after 06 wave 2.** |
| loan-register-header | light | `reference/desktop/loan-register-header.png` | `after/desktop/loan-register-header.png` | Rendered on 86e575a4 (the register no longer crashes). On the reference seed the header reads Owed $8,000.00, Rate 5.49%, Payment $320.00, Paid off Mar 2029 (Feb 2029 in the reference) and Interest to pay $515.26, with Record payment, Payoff planner and Edit loan details. |
| loan-reshape | light | — | `after/desktop/loan-reshape.png` | Rendered: Review payment lines for the 11/05/2026 payment: "It stays that amount and counts for that installment", the interest and fees line, and Add a line. **Re-capture after 06 wave 2.** |
| loan-student-register | light | — | `after/desktop/loan-student-register.png` | Rendered: Student Loan: Owed $12,400.00, 4.25%, $250.00, Paid off Jun 2031, "Next: $185.00 due 12/20/2026. $170.00 set aside · $80.00 still needed", and the monthly scheduled transfer. **Re-capture after 06 wave 2.** |
| payee-default-pair | light | — | `after/desktop/payee-default-pair.png` | Captured; not reviewed one by one. |
| payee-default-pair | dark | — | `after/desktop/payee-default-pair-dark.png` | Captured; not reviewed one by one. |
| payee-default-pair | Arabic | — | `after/desktop/payee-default-pair-ar.png` | Captured; not reviewed one by one. |
| payee-default-pair | large text | — | `after/desktop/payee-default-pair-large.png` | Captured; not reviewed one by one. |
| payee-default-pair | amounts hidden | — | `after/desktop/payee-default-pair-hidden.png` | Captured; not reviewed one by one. |
| payee-needs-updating | light | — | `after/desktop/payee-needs-updating.png` | Rendered on 6c7e21a6 after searching (the list draws only the rows in view): Warehouse Club, "Not used yet · default set", Default category Groceries, Default subcategory "No subcategory" and "Needs updating: Warehouse club can't be chosen any more, so Groceries alone is filled in." |
| payee-needs-updating | dark | — | `after/desktop/payee-needs-updating-dark.png` | Captured in this condition; the note on the light capture: Rendered on 6c7e21a6 after searching (the list draws only the rows in view): Warehouse Club, "Not used yet · default set", Default category Groceries, Default subcategory "No subcategory" and "Needs updating: Warehouse club can't be chosen any more, so Groceries alone is filled in." |
| payee-needs-updating | Arabic | — | `after/desktop/payee-needs-updating-ar.png` | Rendered: the same in Arabic; "Default subcategory", "No subcategory" and the Needs updating note are in English (untranslated yet). |
| payee-needs-updating | large text | — | `after/desktop/payee-needs-updating-large.png` | Captured in this condition; the note on the light capture: Rendered on 6c7e21a6 after searching (the list draws only the rows in view): Warehouse Club, "Not used yet · default set", Default category Groceries, Default subcategory "No subcategory" and "Needs updating: Warehouse club can't be chosen any more, so Groceries alone is filled in." |
| payee-needs-updating | amounts hidden | — | `after/desktop/payee-needs-updating-hidden.png` | Captured in this condition; the note on the light capture: Rendered on 6c7e21a6 after searching (the list draws only the rows in view): Warehouse Club, "Not used yet · default set", Default category Groceries, Default subcategory "No subcategory" and "Needs updating: Warehouse club can't be chosen any more, so Groceries alone is filled in." |
| payee-rule-child | light | — | `after/desktop/payee-rule-child.png` | Rendered: the Import rules tab with the rule editor showing Rule subcategory (Bakery), and the banner "The rules would rename or categorize 2 transactions you already have. Apply to 2 transactions". |
| payee-rule-child | dark | — | `after/desktop/payee-rule-child-dark.png` | Captured in this condition; the note on the light capture: Rendered: the Import rules tab with the rule editor showing Rule subcategory (Bakery), and the banner "The rules would rename or categorize 2 transactions you already have. Apply to 2 transactions". |
| payee-rule-child | Arabic | — | `after/desktop/payee-rule-child-ar.png` | Rendered: editing rule 1 in Arabic; its "Rule subcategory" label is in English (untranslated yet). |
| payee-rule-child | large text | — | `after/desktop/payee-rule-child-large.png` | Captured in this condition; the note on the light capture: Rendered: the Import rules tab with the rule editor showing Rule subcategory (Bakery), and the banner "The rules would rename or categorize 2 transactions you already have. Apply to 2 transactions". |
| payee-rule-child | amounts hidden | — | `after/desktop/payee-rule-child-hidden.png` | Captured in this condition; the note on the light capture: Rendered: the Import rules tab with the rule editor showing Rule subcategory (Bakery), and the banner "The rules would rename or categorize 2 transactions you already have. Apply to 2 transactions". |
| payee-rule-editor | light | `reference/desktop/payee-rule-editor.png` | `after/desktop/payee-rule-editor.png` | Captured; not reviewed one by one. |
| payee-rules-apply | light | — | `after/desktop/payee-rules-apply.png` | Captured; not reviewed one by one. |
| payee-rules-apply | dark | — | `after/desktop/payee-rules-apply-dark.png` | Rendered on 6c7e21a6 (re-taken after the 17:50 screen lock). |
| payee-rules-apply | Arabic | — | `after/desktop/payee-rules-apply-ar.png` | Captured; not reviewed one by one. |
| payee-rules-apply | large text | — | `after/desktop/payee-rules-apply-large.png` | Captured; not reviewed one by one. |
| payee-rules-apply | amounts hidden | — | `after/desktop/payee-rules-apply-hidden.png` | Captured; not reviewed one by one. |
| payees-page | light | `reference/desktop/payees-page.png` | `after/desktop/payees-page.png` | Captured; not reviewed one by one. |
| payees-rules | light | `reference/desktop/payees-rules.png` | `after/desktop/payees-rules.png` | Captured; not reviewed one by one. |
| quick-assign-dialog | light | `reference/desktop/quick-assign-dialog.png` | `after/desktop/quick-assign-dialog.png` | Captured; not reviewed one by one. |
| quick-assign-limit | light | — | `after/desktop/quick-assign-limit.png` | Captured; not reviewed one by one. |
| quick-assign-limit | dark | — | `after/desktop/quick-assign-limit-dark.png` | Captured; not reviewed one by one. |
| quick-assign-limit | Arabic | — | `after/desktop/quick-assign-limit-ar.png` | Rendered: Quick assign: Underfunded in Arabic with the before/after table. |
| quick-assign-limit | large text | — | `after/desktop/quick-assign-limit-large.png` | Captured; not reviewed one by one. |
| quick-assign-limit | amounts hidden | — | `after/desktop/quick-assign-limit-hidden.png` | Captured; not reviewed one by one. |
| real-amounts-prompt | amounts hidden | — | `after/desktop/real-amounts-prompt-hidden.png` | Captured; not reviewed one by one. |
| reconcile | light | `reference/desktop/reconcile.png` | `after/desktop/reconcile.png` | Captured; not reviewed one by one. |
| register-card | light | `reference/desktop/register-card.png` | `after/desktop/register-card.png` | Captured; not reviewed one by one. |
| register-child-filter | light | — | `after/desktop/register-child-filter.png` | Rendered: All transactions filtered by "Category: Groceries › Produc…" for 12/01–12/31/2026: 3 transactions, two of them splits. |
| register-child-filter | dark | — | `after/desktop/register-child-filter-dark.png` | Captured in this condition; the note on the light capture: Rendered: All transactions filtered by "Category: Groceries › Produc…" for 12/01–12/31/2026: 3 transactions, two of them splits. |
| register-child-filter | Arabic | — | `after/desktop/register-child-filter-ar.png` | Captured in this condition; the note on the light capture: Rendered: All transactions filtered by "Category: Groceries › Produc…" for 12/01–12/31/2026: 3 transactions, two of them splits. |
| register-child-filter | large text | — | `after/desktop/register-child-filter-large.png` | Captured in this condition; the note on the light capture: Rendered: All transactions filtered by "Category: Groceries › Produc…" for 12/01–12/31/2026: 3 transactions, two of them splits. |
| register-child-filter | amounts hidden | — | `after/desktop/register-child-filter-hidden.png` | Captured in this condition; the note on the light capture: Rendered: All transactions filtered by "Category: Groceries › Produc…" for 12/01–12/31/2026: 3 transactions, two of them splits. |
| register-date-presets | light | `reference/desktop/register-date-presets.png` | `after/desktop/register-date-presets.png` | Captured; not reviewed one by one. |
| register-filters | light | `reference/desktop/register-filters.png` | `after/desktop/register-filters.png` | Captured; not reviewed one by one. |
| register-paths | light | — | `after/desktop/register-paths.png` | Captured; not reviewed one by one. |
| register-paths | dark | — | `after/desktop/register-paths-dark.png` | Captured; not reviewed one by one. |
| register-paths | Arabic | — | `after/desktop/register-paths-ar.png` | Captured; not reviewed one by one. |
| register-paths | large text | — | `after/desktop/register-paths-large.png` | Captured; not reviewed one by one. |
| register-paths | amounts hidden | — | `after/desktop/register-paths-hidden.png` | Captured; not reviewed one by one. |
| register-paths | wide | — | `after/desktop/register-paths-wide.png` | Captured; not reviewed one by one. |
| register-row-context-menu | light | `reference/desktop/register-row-context-menu.png` | `after/desktop/register-row-context-menu.png` | Captured; not reviewed one by one. |
| reimburse-by-child | light | — | `after/desktop/reimburse-by-child.png` | Rendered: the redesigned Reimburse dialog for the split $96.00 receipt: the fact tile, "$48.00 of $96.00 reimbursed" with the potluck share and Delete…, Full/Partial, Money in, Into account beside Date, From and Memo. |
| reimburse-by-child | dark | — | `after/desktop/reimburse-by-child-dark.png` | Captured in this condition; the note on the light capture: Rendered: the redesigned Reimburse dialog for the split $96.00 receipt: the fact tile, "$48.00 of $96.00 reimbursed" with the potluck share and Delete…, Full/Partial, Money in, Into account beside Date, From and Memo. |
| reimburse-by-child | Arabic | — | `after/desktop/reimburse-by-child-ar.png` | Captured in this condition; the note on the light capture: Rendered: the redesigned Reimburse dialog for the split $96.00 receipt: the fact tile, "$48.00 of $96.00 reimbursed" with the potluck share and Delete…, Full/Partial, Money in, Into account beside Date, From and Memo. |
| reimburse-by-child | large text | — | `after/desktop/reimburse-by-child-large.png` | Captured in this condition; the note on the light capture: Rendered: the redesigned Reimburse dialog for the split $96.00 receipt: the fact tile, "$48.00 of $96.00 reimbursed" with the potluck share and Delete…, Full/Partial, Money in, Into account beside Date, From and Memo. |
| reimburse-by-child | amounts hidden | — | `after/desktop/reimburse-by-child-hidden.png` | Captured in this condition; the note on the light capture: Rendered: the redesigned Reimburse dialog for the split $96.00 receipt: the fact tile, "$48.00 of $96.00 reimbursed" with the potluck share and Delete…, Full/Partial, Money in, Into account beside Date, From and Memo. |
| reimburse-dialog | light | `reference/desktop/reimburse-dialog.png` | `after/desktop/reimburse-dialog.png` | Rendered on 86e575a4: the Reimburse redesign, after Pay card: the expense as a fact tile, Full/Partial, then Into account beside Date, From and Memo. |
| reimburse-dialog | dark | `reference/desktop/reimburse-dialog.png` | `after/desktop/reimburse-dialog-dark.png` | Rendered on 86e575a4: the redesign in dark. |
| reimburse-dialog | Arabic | `reference/desktop/reimburse-dialog.png` | `after/desktop/reimburse-dialog-ar.png` | Rendered on 86e575a4: the redesign right to left, amounts in riyal. |
| report-balance-sheet | light | `reference/desktop/report-balance-sheet.png` | `after/desktop/report-balance-sheet.png` | Captured; not reviewed one by one. |
| report-balance-sheet | dark | `reference/desktop/report-balance-sheet-dark.png` | `after/desktop/report-balance-sheet-dark.png` | Captured; not reviewed one by one. |
| report-forecast | light | `reference/desktop/report-forecast.png` | `after/desktop/report-forecast.png` | Captured; not reviewed one by one. |
| report-spending | light | `reference/desktop/report-spending.png` | `after/desktop/report-spending.png` | Captured; not reviewed one by one. |
| report-spending | dark | `reference/desktop/report-spending-dark.png` | `after/desktop/report-spending-dark.png` | Captured; not reviewed one by one. |
| report-spending | Arabic | `reference/desktop/report-spending-ar.png` | `after/desktop/report-spending-ar.png` | Captured; not reviewed one by one. |
| report-spending-group | light | `reference/desktop/report-spending-group.png` | `after/desktop/report-spending-group.png` | Captured; not reviewed one by one. |
| report-subcategory-rows | light | — | `after/desktop/report-subcategory-rows.png` | Captured; not reviewed one by one. |
| report-subcategory-rows | dark | — | `after/desktop/report-subcategory-rows-dark.png` | Captured; not reviewed one by one. |
| report-subcategory-rows | Arabic | — | `after/desktop/report-subcategory-rows-ar.png` | Captured; not reviewed one by one. |
| report-subcategory-rows | large text | — | `after/desktop/report-subcategory-rows-large.png` | Captured; not reviewed one by one. |
| report-subcategory-rows | amounts hidden | — | `after/desktop/report-subcategory-rows-hidden.png` | Captured; not reviewed one by one. |
| report-subcategory-rows | wide | — | `after/desktop/report-subcategory-rows-wide.png` | Captured; not reviewed one by one. |
| report-transactions-dialog | light | `reference/desktop/report-transactions-dialog.png` | `after/desktop/report-transactions-dialog.png` | Rendered; matches the reference: Groceries, 12/01–12/31/2026, Spent $310.00 / 2 transactions / Average $155.00, two rows, Open in register and Done. |
| reports-overview | light | `reference/desktop/reports-overview.png` | `after/desktop/reports-overview.png` | Captured; not reviewed one by one. |
| review-declined | light | — | `after/desktop/review-declined.png` | Rendered: after Later, Edit account keeps the switch on and shows "Not saved." in red, and the toast reads "Not saved. Your change is still here to try again. Try again". **Re-capture after storage and sync integration.** |
| saved-views | light | — | `after/desktop/saved-views.png` | Captured; not reviewed one by one. |
| saved-views | dark | — | `after/desktop/saved-views-dark.png` | Captured; not reviewed one by one. |
| saved-views | Arabic | — | `after/desktop/saved-views-ar.png` | Captured; not reviewed one by one. |
| saved-views | large text | — | `after/desktop/saved-views-large.png` | Captured; not reviewed one by one. |
| saved-views | amounts hidden | — | `after/desktop/saved-views-hidden.png` | Captured; not reviewed one by one. |
| schedule-editor | light | `reference/desktop/schedule-editor.png` | `after/desktop/schedule-editor.png` | Captured; not reviewed one by one. |
| schedules-modal | light | `reference/desktop/schedules-modal.png` | `after/desktop/schedules-modal.png` | Captured; not reviewed one by one. |
| settings-account-sync | light | `reference/desktop/settings-account-sync.png` | `after/desktop/settings-account-sync.png` | Captured; not reviewed one by one. |
| settings-backup | light | `reference/desktop/settings-backup.png` | `after/desktop/settings-backup.png` | Captured; not reviewed one by one. |
| settings-budget-transactions | light | `reference/desktop/settings-budget-transactions.png` | `after/desktop/settings-budget-transactions.png` | Captured; not reviewed one by one. |
| settings-general-privacy | light | `reference/desktop/settings-general-privacy.png` | `after/desktop/settings-general-privacy.png` | Captured; not reviewed one by one. |
| settings-privacy | light | — | `after/desktop/settings-privacy.png` | Captured; not reviewed one by one. |
| settings-privacy | dark | — | `after/desktop/settings-privacy-dark.png` | Captured; not reviewed one by one. |
| settings-privacy | Arabic | — | `after/desktop/settings-privacy-ar.png` | Captured; not reviewed one by one. |
| settings-privacy | large text | — | `after/desktop/settings-privacy-large.png` | Captured; not reviewed one by one. |
| settings-privacy | amounts hidden | — | `after/desktop/settings-privacy-hidden.png` | Captured; not reviewed one by one. |
| shared-loan-category | light | — | `after/desktop/shared-loan-category.png` | Rendered: Student & Personal Loans: Loan plans $170.00 of $400.00 (Target 42% funded), Unpaid from earlier months $150.00, Minimum payment $335.00, Scheduled extra $65.00, "A minimum payment is past due.", "$230.00 more needed by November 28th" with Assign, and Pays Student Loan. **Re-capture after 06 wave 2.** |
| sidebar-account-menu | light | `reference/desktop/sidebar-account-menu.png` | `after/desktop/sidebar-account-menu.png` | Captured; not reviewed one by one. |
| sidebar-account-sections | light | — | `after/desktop/sidebar-account-sections.png` | Captured; not reviewed one by one. |
| sidebar-account-sections | dark | — | `after/desktop/sidebar-account-sections-dark.png` | Captured; not reviewed one by one. |
| sidebar-account-sections | Arabic | — | `after/desktop/sidebar-account-sections-ar.png` | Captured; not reviewed one by one. |
| sidebar-account-sections | large text | — | `after/desktop/sidebar-account-sections-large.png` | Captured; not reviewed one by one. |
| sidebar-account-sections | amounts hidden | — | `after/desktop/sidebar-account-sections-hidden.png` | Captured; not reviewed one by one. |
| subcategory-archived | light | — | `after/desktop/subcategory-archived.png` | Captured; not reviewed one by one. |
| subcategory-archived | Arabic | — | `after/desktop/subcategory-archived-ar.png` | Captured; not reviewed one by one. |
| subcategory-manager | light | — | `after/desktop/subcategory-manager.png` | Rendered: the Groceries inspector's Subcategories: four children with rename and archive, New subcategory, "1 archived"; the long name is cut ("Organic fruit and vegetables fr…"). |
| subcategory-manager | dark | — | `after/desktop/subcategory-manager-dark.png` | Captured in this condition; the note on the light capture: Rendered: the Groceries inspector's Subcategories: four children with rename and archive, New subcategory, "1 archived"; the long name is cut ("Organic fruit and vegetables fr…"). |
| subcategory-manager | Arabic | — | `after/desktop/subcategory-manager-ar.png` | Captured in this condition; the note on the light capture: Rendered: the Groceries inspector's Subcategories: four children with rename and archive, New subcategory, "1 archived"; the long name is cut ("Organic fruit and vegetables fr…"). |
| subcategory-manager | large text | — | `after/desktop/subcategory-manager-large.png` | Captured in this condition; the note on the light capture: Rendered: the Groceries inspector's Subcategories: four children with rename and archive, New subcategory, "1 archived"; the long name is cut ("Organic fruit and vegetables fr…"). |
| subcategory-manager | amounts hidden | — | `after/desktop/subcategory-manager-hidden.png` | Captured in this condition; the note on the light capture: Rendered: the Groceries inspector's Subcategories: four children with rename and archive, New subcategory, "1 archived"; the long name is cut ("Organic fruit and vegetables fr…"). |
| subcategory-manager | wide | — | `after/desktop/subcategory-manager-wide.png` | Captured in this condition; the note on the light capture: Rendered: the Groceries inspector's Subcategories: four children with rename and archive, New subcategory, "1 archived"; the long name is cut ("Organic fruit and vegetables fr…"). |
| target-forecast-treatment | light | — | `after/desktop/target-forecast-treatment.png` | Rendered: the target editor scrolled to Forecast treatment (Everyday spending) with its explanation. The budget shows the new "Last month's overspending" notice and "2 transactions need a category". |
| target-forecast-treatment | dark | — | `after/desktop/target-forecast-treatment-dark.png` | Captured in this condition; the note on the light capture: Rendered: the target editor scrolled to Forecast treatment (Everyday spending) with its explanation. The budget shows the new "Last month's overspending" notice and "2 transactions need a category". |
| target-forecast-treatment | Arabic | — | `after/desktop/target-forecast-treatment-ar.png` | Captured in this condition; the note on the light capture: Rendered: the target editor scrolled to Forecast treatment (Everyday spending) with its explanation. The budget shows the new "Last month's overspending" notice and "2 transactions need a category". |
| target-forecast-treatment | large text | — | `after/desktop/target-forecast-treatment-large.png` | Captured in this condition; the note on the light capture: Rendered: the target editor scrolled to Forecast treatment (Everyday spending) with its explanation. The budget shows the new "Last month's overspending" notice and "2 transactions need a category". |
| target-forecast-treatment | amounts hidden | — | `after/desktop/target-forecast-treatment-hidden.png` | Captured in this condition; the note on the light capture: Rendered: the target editor scrolled to Forecast treatment (Everyday spending) with its explanation. The budget shows the new "Last month's overspending" notice and "2 transactions need a category". |
| transaction-full-form | light | `reference/desktop/transaction-full-form.png` | `after/desktop/transaction-full-form.png` | Captured; not reviewed one by one. |
| transaction-full-form-split | light | `reference/desktop/transaction-full-form-split.png` | `after/desktop/transaction-full-form-split.png` | Captured; not reviewed one by one. |
| transaction-inline-editor | light | `reference/desktop/transaction-inline-editor.png` | `after/desktop/transaction-inline-editor.png` | Captured; not reviewed one by one. |
| transaction-inline-editor | dark | `reference/desktop/transaction-inline-editor-dark.png` | `after/desktop/transaction-inline-editor-dark.png` | Captured; not reviewed one by one. |
| transaction-inline-editor | Arabic | `reference/desktop/transaction-inline-editor-ar.png` | `after/desktop/transaction-inline-editor-ar.png` | Captured; not reviewed one by one. |
| transaction-inline-split | light | `reference/desktop/transaction-inline-split.png` | `after/desktop/transaction-inline-split.png` | Captured; not reviewed one by one. |
| undo-toast | light | `reference/desktop/undo-toast.png` | `after/desktop/undo-toast.png` | Rendered; matches the reference: "Transaction deleted. Undo". |

### iPhone 17, iOS 27

| Surface | Condition | Reference | After | Notes |
|---|---|---|---|---|
| account-balance-mode | light | — | `after/ios/account-balance-mode.png` | Captured; not reviewed one by one. |
| account-balance-mode | dark | — | `after/ios/account-balance-mode-dark.png` | Captured; not reviewed one by one. |
| account-balance-mode | Arabic | — | `after/ios/account-balance-mode-ar.png` | Captured; not reviewed one by one. |
| account-balance-mode | large text | — | `after/ios/account-balance-mode-large.png` | Captured; not reviewed one by one. |
| account-balance-mode | amounts hidden | — | `after/ios/account-balance-mode-hidden.png` | Captured; not reviewed one by one. |
| account-create | light | `reference/ios/account-create.png` | `after/ios/account-create.png` | Captured; not reviewed one by one. |
| account-impact-confirm | light | — | `after/ios/account-impact-confirm.png` | Rendered: "Close Everyday Checking?" lists the scheduled transactions that stay and ends "Loans: 3". |
| account-impact-confirm | dark | — | `after/ios/account-impact-confirm-dark.png` | Captured in this condition; the note on the light capture: Rendered: "Close Everyday Checking?" lists the scheduled transactions that stay and ends "Loans: 3". |
| account-impact-confirm | Arabic | — | `after/ios/account-impact-confirm-ar.png` | Captured in this condition; the note on the light capture: Rendered: "Close Everyday Checking?" lists the scheduled transactions that stay and ends "Loans: 3". |
| account-impact-confirm | large text | — | `after/ios/account-impact-confirm-large.png` | Captured in this condition; the note on the light capture: Rendered: "Close Everyday Checking?" lists the scheduled transactions that stay and ends "Loans: 3". |
| account-impact-confirm | amounts hidden | — | `after/ios/account-impact-confirm-hidden.png` | Captured in this condition; the note on the light capture: Rendered: "Close Everyday Checking?" lists the scheduled transactions that stay and ends "Loans: 3". |
| account-menu | light | — | `after/ios/account-menu.png` | Rendered: Edit account, Reconcile, Make a payment, Move up (dimmed at the top of its section), Move down, Close account. |
| account-menu | dark | — | `after/ios/account-menu-dark.png` | Captured in this condition; the note on the light capture: Rendered: Edit account, Reconcile, Make a payment, Move up (dimmed at the top of its section), Move down, Close account. |
| account-menu | Arabic | — | `after/ios/account-menu-ar.png` | Captured in this condition; the note on the light capture: Rendered: Edit account, Reconcile, Make a payment, Move up (dimmed at the top of its section), Move down, Close account. |
| account-menu | large text | — | `after/ios/account-menu-large.png` | Captured in this condition; the note on the light capture: Rendered: Edit account, Reconcile, Make a payment, Move up (dimmed at the top of its section), Move down, Close account. |
| account-menu | amounts hidden | — | `after/ios/account-menu-hidden.png` | Captured in this condition; the note on the light capture: Rendered: Edit account, Reconcile, Make a payment, Move up (dimmed at the top of its section), Move down, Close account. |
| account-protection-switch | light | — | `after/ios/account-protection-switch.png` | Captured; not reviewed one by one. |
| account-protection-switch | dark | — | `after/ios/account-protection-switch-dark.png` | Captured; not reviewed one by one. |
| account-protection-switch | Arabic | — | `after/ios/account-protection-switch-ar.png` | Captured; not reviewed one by one. |
| account-protection-switch | large text | — | `after/ios/account-protection-switch-large.png` | Captured; not reviewed one by one. |
| account-protection-switch | amounts hidden | — | `after/ios/account-protection-switch-hidden.png` | Captured; not reviewed one by one. |
| accounts-list | light | `reference/ios/accounts-list.png` | `after/ios/accounts-list.png` | Captured; not reviewed one by one. |
| accounts-list | dark | `reference/ios/accounts-list-dark.png` | `after/ios/accounts-list-dark.png` | Captured; not reviewed one by one. |
| accounts-list | Arabic | `reference/ios/accounts-list-ar.png` | `after/ios/accounts-list-ar.png` | Captured; not reviewed one by one. |
| accounts-list-rules | light | — | `after/ios/accounts-list-rules.png` | Rendered: Cash, Credit and Tracking sections; the three loans are under Tracking. |
| accounts-list-rules | dark | — | `after/ios/accounts-list-rules-dark.png` | Captured in this condition; the note on the light capture: Rendered: Cash, Credit and Tracking sections; the three loans are under Tracking. |
| accounts-list-rules | Arabic | — | `after/ios/accounts-list-rules-ar.png` | Captured in this condition; the note on the light capture: Rendered: Cash, Credit and Tracking sections; the three loans are under Tracking. |
| accounts-list-rules | large text | — | `after/ios/accounts-list-rules-large.png` | Rendered at Accessibility XL. **Defect:** account names are cut to a letter or two ("Ev / e… / C…", "Hi / g… / Sa…") beside full-width balances. |
| accounts-list-rules | amounts hidden | — | `after/ios/accounts-list-rules-hidden.png` | Captured in this condition; the note on the light capture: Rendered: Cash, Credit and Tracking sections; the three loans are under Tracking. |
| activity-by-child | light | — | `after/ios/activity-by-child.png` | Rendered: Spending by subcategory with Spending $358.00 and one row per child. |
| activity-by-child | dark | — | `after/ios/activity-by-child-dark.png` | Captured in this condition; the note on the light capture: Rendered: Spending by subcategory with Spending $358.00 and one row per child. |
| activity-by-child | large text | — | `after/ios/activity-by-child-large.png` | Captured in this condition; the note on the light capture: Rendered: Spending by subcategory with Spending $358.00 and one row per child. |
| activity-by-child | amounts hidden | — | `after/ios/activity-by-child-hidden.png` | Captured in this condition; the note on the light capture: Rendered: Spending by subcategory with Spending $358.00 and one row per child. |
| balance-sheet-loan-row | light | — | `after/ios/balance-sheet-loan-row.png` | Rendered: the Loans group opened (Auto Loan, Student Loan, Personal Loan) and the Auto Loan row's menu: Loan details & payoff, Record payment. **Re-capture after 06 wave 2.** |
| balance-sheet-loans | light | — | `after/ios/balance-sheet-loans.png` | Rendered: Liabilities with Loans $24,643.92 among the totals. **Re-capture after 06 wave 2.** |
| bank-import-review | light | `reference/ios/bank-import-review.png` | `after/ios/bank-import-review.png` | Captured; not reviewed one by one. |
| bank-review-schedule-option | light | — | `after/ios/bank-review-schedule-option.png` | Rendered, but the rows' choice menus are closed, so the "Add as the scheduled …" option inside the phone plan's menu isn't visible. **Outstanding:** the scene now opens that menu; re-run. |
| bank-review-schedule-option | Arabic | — | `after/ios/bank-review-schedule-option-ar.png` | Captured in this condition; the note on the light capture: Rendered, but the rows' choice menus are closed, so the "Add as the scheduled …" option inside the phone plan's menu isn't visible. **Outstanding:** the scene now opens that menu; re-run. |
| bank-review-suggestion | light | — | `after/ios/bank-review-suggestion.png` | Rendered: "1 row needs a choice before importing", the reason "Same amount, another payee: choose the matching transaction, or add it as new", and "Suggested: same payee" on the Oakwood match. |
| bank-review-suggestion | dark | — | `after/ios/bank-review-suggestion-dark.png` | Captured in this condition; the note on the light capture: Rendered: "1 row needs a choice before importing", the reason "Same amount, another payee: choose the matching transaction, or add it as new", and "Suggested: same payee" on the Oakwood match. |
| bank-review-suggestion | Arabic | — | `after/ios/bank-review-suggestion-ar.png` | Captured in this condition; the note on the light capture: Rendered: "1 row needs a choice before importing", the reason "Same amount, another payee: choose the matching transaction, or add it as new", and "Suggested: same payee" on the Oakwood match. |
| bank-review-suggestion | large text | — | `after/ios/bank-review-suggestion-large.png` | Captured in this condition; the note on the light capture: Rendered: "1 row needs a choice before importing", the reason "Same amount, another payee: choose the matching transaction, or add it as new", and "Suggested: same payee" on the Oakwood match. |
| bank-review-suggestion | amounts hidden | — | `after/ios/bank-review-suggestion-hidden.png` | Captured in this condition; the note on the light capture: Rendered: "1 row needs a choice before importing", the reason "Same amount, another payee: choose the matching transaction, or add it as new", and "Suggested: same payee" on the Oakwood match. |
| budget-actions-menu | light | — | `after/ios/budget-actions-menu.png` | Rendered: the ⋯ menu with Undo, Redo, Weekly check-in, Hide amounts, Budgets, Assistant, Account & sync, Settings & data. |
| budget-actions-menu | dark | — | `after/ios/budget-actions-menu-dark.png` | Captured in this condition; the note on the light capture: Rendered: the ⋯ menu with Undo, Redo, Weekly check-in, Hide amounts, Budgets, Assistant, Account & sync, Settings & data. |
| budget-actions-menu | Arabic | — | `after/ios/budget-actions-menu-ar.png` | Captured in this condition; the note on the light capture: Rendered: the ⋯ menu with Undo, Redo, Weekly check-in, Hide amounts, Budgets, Assistant, Account & sync, Settings & data. |
| budget-actions-menu | large text | — | `after/ios/budget-actions-menu-large.png` | Captured in this condition; the note on the light capture: Rendered: the ⋯ menu with Undo, Redo, Weekly check-in, Hide amounts, Budgets, Assistant, Account & sync, Settings & data. |
| budget-actions-menu | amounts hidden | — | `after/ios/budget-actions-menu-hidden.png` | Captured in this condition; the note on the light capture: Rendered: the ⋯ menu with Undo, Redo, Weekly check-in, Hide amounts, Budgets, Assistant, Account & sync, Settings & data. |
| budget-overview | light | — | `after/ios/budget-overview.png` | Rendered: the review notice for 2 transactions without a category, Uncategorized −$28.55 (Needs a category), and Student & Personal Loans needing $230.00 by November 28th. |
| budget-overview | dark | — | `after/ios/budget-overview-dark.png` | Captured in this condition; the note on the light capture: Rendered: the review notice for 2 transactions without a category, Uncategorized −$28.55 (Needs a category), and Student & Personal Loans needing $230.00 by November 28th. |
| budget-overview | Arabic | — | `after/ios/budget-overview-ar.png` | Captured in this condition; the note on the light capture: Rendered: the review notice for 2 transactions without a category, Uncategorized −$28.55 (Needs a category), and Student & Personal Loans needing $230.00 by November 28th. |
| budget-overview | large text | — | `after/ios/budget-overview-large.png` | Captured in this condition; the note on the light capture: Rendered: the review notice for 2 transactions without a category, Uncategorized −$28.55 (Needs a category), and Student & Personal Loans needing $230.00 by November 28th. |
| budget-overview | amounts hidden | — | `after/ios/budget-overview-hidden.png` | Captured in this condition; the note on the light capture: Rendered: the review notice for 2 transactions without a category, Uncategorized −$28.55 (Needs a category), and Student & Personal Loans needing $230.00 by November 28th. |
| budget-page | light | `reference/ios/budget-page.png` | `after/ios/budget-page.png` | Captured; not reviewed one by one. |
| bulk-categorize-children | light | — | `after/ios/bulk-categorize-children.png` | Rendered: the Categorize 2 picker. It shows no subcategory chevrons: `-open select` picks an entry that can't take a child. |
| bulk-categorize-children | dark | — | `after/ios/bulk-categorize-children-dark.png` | Captured in this condition; the note on the light capture: Rendered: the Categorize 2 picker. It shows no subcategory chevrons: `-open select` picks an entry that can't take a child. |
| bulk-categorize-children | Arabic | — | `after/ios/bulk-categorize-children-ar.png` | Captured in this condition; the note on the light capture: Rendered: the Categorize 2 picker. It shows no subcategory chevrons: `-open select` picks an entry that can't take a child. |
| bulk-categorize-children | large text | — | `after/ios/bulk-categorize-children-large.png` | Captured in this condition; the note on the light capture: Rendered: the Categorize 2 picker. It shows no subcategory chevrons: `-open select` picks an entry that can't take a child. |
| bulk-categorize-children | amounts hidden | — | `after/ios/bulk-categorize-children-hidden.png` | Captured in this condition; the note on the light capture: Rendered: the Categorize 2 picker. It shows no subcategory chevrons: `-open select` picks an entry that can't take a child. |
| card-payment | light | `reference/ios/card-payment.png` | `after/ios/card-payment.png` | Captured; not reviewed one by one. |
| card-payment-sources | light | — | `after/ios/card-payment-sources.png` | Captured; not reviewed one by one. |
| card-payment-sources | dark | — | `after/ios/card-payment-sources-dark.png` | Captured; not reviewed one by one. |
| card-payment-sources | Arabic | — | `after/ios/card-payment-sources-ar.png` | Captured; not reviewed one by one. |
| card-payment-sources | large text | — | `after/ios/card-payment-sources-large.png` | Rendered at Accessibility XL: the source options wrap inside words ("What' / s set / aside", "Re- / wards Card"). |
| card-payment-sources | amounts hidden | — | `after/ios/card-payment-sources-hidden.png` | Captured; not reviewed one by one. |
| card-register | light | `reference/ios/card-register.png` | `after/ios/card-register.png` | Captured; not reviewed one by one. |
| category-arrange | light | `reference/ios/category-arrange.png` | `after/ios/category-arrange.png` | Captured; not reviewed one by one. |
| category-assign | light | `reference/ios/category-assign.png` | `after/ios/category-assign.png` | Captured; not reviewed one by one. |
| category-delete | light | `reference/ios/category-delete.png` | `after/ios/category-delete.png` | Rendered. Now the replacement view (03b) instead of the old confirmation. **Defect:** reads "It has 5 transactions, 1 loans, its assigned money": `%lld loans` (and `%lld payee defaults`) have no entry in Localizable.xcstrings, so there is no plural. The Before and after table is headed "January" on 17 December; desktop's table has no month. |
| category-delete-keep | light | — | `after/ios/category-delete-keep.png` | Rendered: Groceries chosen as the destination, the "Keep Snacks as a subcategory of Groceries" switch (off), and a Groceries row in Before and after. |
| category-delete-replacement | light | — | `after/ios/category-delete-replacement.png` | Rendered: deleting Snacks moves its history into Unassigned, with "Before and after, January". |
| category-delete-replacement | dark | — | `after/ios/category-delete-replacement-dark.png` | Captured in this condition; the note on the light capture: Rendered: deleting Snacks moves its history into Unassigned, with "Before and after, January". |
| category-delete-replacement | large text | — | `after/ios/category-delete-replacement-large.png` | Captured in this condition; the note on the light capture: Rendered: deleting Snacks moves its history into Unassigned, with "Before and after, January". |
| category-delete-replacement | amounts hidden | — | `after/ios/category-delete-replacement-hidden.png` | Captured in this condition; the note on the light capture: Rendered: deleting Snacks moves its history into Unassigned, with "Before and after, January". |
| category-details | light | `reference/ios/category-details.png` | `after/ios/category-details.png` | Captured; not reviewed one by one. |
| category-menu | light | `reference/ios/category-menu.png` | `after/ios/category-menu.png` | Captured; not reviewed one by one. |
| category-picker | light | `reference/ios/category-picker.png` | `after/ios/category-picker.png` | Captured; not reviewed one by one. |
| category-picker-children | light | — | `after/ios/category-picker-children.png` | Rendered: Groceries opened to its four children; the long name wraps. |
| category-picker-children | dark | — | `after/ios/category-picker-children-dark.png` | Captured in this condition; the note on the light capture: Rendered: Groceries opened to its four children; the long name wraps. |
| category-picker-children | Arabic | — | `after/ios/category-picker-children-ar.png` | Captured in this condition; the note on the light capture: Rendered: Groceries opened to its four children; the long name wraps. |
| category-picker-children | large text | — | `after/ios/category-picker-children-large.png` | Captured in this condition; the note on the light capture: Rendered: Groceries opened to its four children; the long name wraps. |
| category-picker-children | amounts hidden | — | `after/ios/category-picker-children-hidden.png` | Captured in this condition; the note on the light capture: Rendered: Groceries opened to its four children; the long name wraps. |
| category-sheet-loan | light | `reference/ios/category-sheet-loan.png` | `after/ios/category-sheet-loan.png` | Captured; not reviewed one by one. |
| category-sheet-loan-section | light | `reference/ios/category-sheet-loan-section.png` | `after/ios/category-sheet-loan-section.png` | Rendered: the Car Payment sheet opens at its header ($320.00 Available, Funded); the Pays Auto Loan section is further down. The reference opened scrolled to How it adds up. |
| category-sheet-needs | light | `reference/ios/category-sheet-needs.png` | `after/ios/category-sheet-needs.png` | Captured; not reviewed one by one. |
| category-sheet-needs | dark | `reference/ios/category-sheet-needs-dark.png` | `after/ios/category-sheet-needs-dark.png` | Captured; not reviewed one by one. |
| category-sheet-needs | Arabic | `reference/ios/category-sheet-needs-ar.png` | `after/ios/category-sheet-needs-ar.png` | Captured; not reviewed one by one. |
| category-target-editor | light | `reference/ios/category-target-editor.png` | `after/ios/category-target-editor.png` | Captured; not reviewed one by one. |
| confirm-delete-transaction | light | `reference/ios/confirm-delete-transaction.png` | `after/ios/confirm-delete-transaction.png` | Captured; not reviewed one by one. |
| edit-review-reconciled | light | — | `after/ios/edit-review-reconciled.png` | Captured; not reviewed one by one. **Re-capture after storage and sync integration.** |
| edit-review-upgrade | light | — | `after/ios/edit-review-upgrade.png` | Rendered: the upgrade review sheet: the feature that needs the newer format (Asking before reconciled entries change), the editing-only-with-this-release line, the notice to update other devices, the backup line, and Later / Upgrade this budget. **Defect:** the navigation title is cut to "Upgrad…" between the two buttons. **Re-capture after storage and sync integration.** |
| editor-child | light | — | `after/ios/editor-child.png` | Rendered: Category reads "Coffee & Cafés › Espresso bar". |
| editor-child | dark | — | `after/ios/editor-child-dark.png` | Captured in this condition; the note on the light capture: Rendered: Category reads "Coffee & Cafés › Espresso bar". |
| editor-child | Arabic | — | `after/ios/editor-child-ar.png` | Captured in this condition; the note on the light capture: Rendered: Category reads "Coffee & Cafés › Espresso bar". |
| editor-child | large text | — | `after/ios/editor-child-large.png` | Captured in this condition; the note on the light capture: Rendered: Category reads "Coffee & Cafés › Espresso bar". |
| editor-child | amounts hidden | — | `after/ios/editor-child-hidden.png` | Captured in this condition; the note on the light capture: Rendered: Category reads "Coffee & Cafés › Espresso bar". |
| editor-split-children | light | — | `after/ios/editor-split-children.png` | Rendered: the potluck share deposit (+$48.00) split by child: Groceries › Produce 27.00, › Pantry staples 15.00, › Household supplies 6.00, "Fully split". |
| editor-split-children | dark | — | `after/ios/editor-split-children-dark.png` | Captured in this condition; the note on the light capture: Rendered: the potluck share deposit (+$48.00) split by child: Groceries › Produce 27.00, › Pantry staples 15.00, › Household supplies 6.00, "Fully split". |
| editor-split-children | Arabic | — | `after/ios/editor-split-children-ar.png` | Captured in this condition; the note on the light capture: Rendered: the potluck share deposit (+$48.00) split by child: Groceries › Produce 27.00, › Pantry staples 15.00, › Household supplies 6.00, "Fully split". |
| editor-split-children | large text | — | `after/ios/editor-split-children-large.png` | Captured in this condition; the note on the light capture: Rendered: the potluck share deposit (+$48.00) split by child: Groceries › Produce 27.00, › Pantry staples 15.00, › Household supplies 6.00, "Fully split". |
| editor-split-children | amounts hidden | — | `after/ios/editor-split-children-hidden.png` | Captured in this condition; the note on the light capture: Rendered: the potluck share deposit (+$48.00) split by child: Groceries › Produce 27.00, › Pantry staples 15.00, › Household supplies 6.00, "Fully split". |
| forecast-due-now | light | — | `after/ios/forecast-due-now.png` | Rendered: Due now lists Personal Loan (due 11/28/2026), Car Payment (due 12/05/2026) and Mobile phone plan (due 12/16/2026), each "Counted on 12/18/2026". Below, Coming up shows "Personal Loan · planned loan p…" and the Auto Loan's planned transfer as **"No payee"** (Everyday Checking · Car Payment, due 12/05/2026). **Re-capture after 06 wave 2.** |
| forecast-planned-loan-row | light | — | `after/ios/forecast-planned-loan-row.png` | Rendered, but only the Forecast's top (Balances); the scene didn't scroll to Coming up, where the loan's planned row is. **Outstanding:** the scene now scrolls; re-run. **Re-capture after 06 wave 2.** |
| learn-checkin-reminder | light | — | `after/ios/learn-checkin-reminder.png` | Captured; not reviewed one by one. **Re-capture after the help agent.** |
| learn-reminder | light | `reference/ios/learn-reminder.png` | `after/ios/learn-reminder.png` | Rendered: Learn with Start here (How budgeting works) and The method. |
| linked-target | light | — | `after/ios/linked-target.png` | Rendered: Car Payment with Loan plan $320.00 and Minimum payment $320.00 as rows. **Re-capture after 06 wave 2.** |
| loan-category-section | light | — | `after/ios/loan-category-section.png` | Rendered: Car Payment opened over the budget with Upcoming, Loan plan, Minimum payment and Edit plan. **Re-capture after 06 wave 2.** |
| loan-compare | light | — | `after/ios/loan-compare.png` | Rendered: Compare debts with Highest rate first / Smallest balance first and the three loans in order with Open its plan. **Re-capture after 06 wave 2.** |
| loan-details | light | `reference/ios/loan-details.png` | `after/ios/loan-details.png` | Rendered. The Payoff plan section ("No payoff plan yet…", Set up payoff plan, Compare debts) now comes before Loan details. Paid off reads Mar 2029, where the reference has Feb 2029: the engine's quote moved by a month on the same seed. |
| loan-details-planner | light | — | `after/ios/loan-details-planner.png` | Rendered: the late notice, Record payment and Needs a look: the 10/05/2026 payment without interest (Add estimate, Waive the interest ($39.53)), and the transfers due 12/05/2026 and **01/05/2027** "hasn't been recorded yet" (the second is still in the future on 17 December), each with Enter the transfer / Skip it. **Re-capture after 06 wave 2.** |
| loan-header | light | — | `after/ios/loan-header.png` | Rendered: Owed $8,083.45, Paid off Feb 2029, "Late: $320.00 was due 12/05/2026", "Needs a look: open Loan details & payoff", Record payment and Loan details & payoff. **Re-capture after 06 wave 2.** |
| loan-issues | light | — | `after/ios/loan-issues.png` | Rendered (the same Needs a look section). The "Skip it: a payment stood in for it" buttons wrap to two lines. **Re-capture after 06 wave 2.** |
| loan-list-planner | light | — | `after/ios/loan-list-planner.png` | Rendered: Owed on 3 loans $24,643.92, the three loans with payment, rate and payoff, and Compare debts. **Re-capture after 06 wave 2.** |
| loan-payment | light | `reference/ios/loan-payment.png` | `after/ios/loan-payment.png` | Captured; not reviewed one by one. |
| loan-payment-lines | light | — | `after/ios/loan-payment-lines.png` | Rendered: Pay Auto Loan scrolled to the installment line and "Owed after: $7,800.43". **Re-capture after 06 wave 2.** |
| loan-payment-planned | light | — | `after/ios/loan-payment-planned.png` | Rendered: Pay Auto Loan with Where this payment goes, "Late: $320.00 was due 12/05/2026", Counts toward (The next installment due) and the installment line. **Re-capture after 06 wave 2.** |
| loan-plan-form | light | — | `after/ios/loan-plan-form.png` | Rendered: Edit plan with First due date, Pay (the required payment), Set the money aside in Car Payment, Pay from, Monthly transfer, Pause transfers, "Paid off February 2029: 27 payments, the last $289.70, with $526.25 of interest", and Remove plan. **Re-capture after 06 wave 2.** |
| loan-plan-section | light | — | `after/ios/loan-plan-section.png` | Rendered: Rate changes, What if (Extra each month, One-off payment now, Pay off by a date…) and Current plan (Feb 2029, 2 years 3 months, $526.25 interest). **Re-capture after 06 wave 2.** |
| loan-planner | light | `reference/ios/loan-planner.png` | `after/ios/loan-planner.png` | Rendered; as the reference except Paid off Mar 2029. |
| loan-register-header | light | `reference/ios/loan-register-header.png` | `after/ios/loan-register-header.png` | Rendered; as the reference except Paid off Mar 2029 (Feb 2029 in the reference). |
| loan-reshape | light | — | `after/ios/loan-reshape.png` | Rendered: Review payment lines for the 11/05/2026 payment, with Charge type, Amount, the payment's category and Add a line. **Re-capture after 06 wave 2.** |
| payee-default-pair | light | — | `after/ios/payee-default-pair.png` | Rendered: Default category Groceries, Default subcategory Produce, and "Apply to 1 earlier transaction". |
| payee-default-pair | dark | — | `after/ios/payee-default-pair-dark.png` | Captured in this condition; the note on the light capture: Rendered: Default category Groceries, Default subcategory Produce, and "Apply to 1 earlier transaction". |
| payee-default-pair | Arabic | — | `after/ios/payee-default-pair-ar.png` | Captured in this condition; the note on the light capture: Rendered: Default category Groceries, Default subcategory Produce, and "Apply to 1 earlier transaction". |
| payee-default-pair | large text | — | `after/ios/payee-default-pair-large.png` | Captured in this condition; the note on the light capture: Rendered: Default category Groceries, Default subcategory Produce, and "Apply to 1 earlier transaction". |
| payee-default-pair | amounts hidden | — | `after/ios/payee-default-pair-hidden.png` | Captured in this condition; the note on the light capture: Rendered: Default category Groceries, Default subcategory Produce, and "Apply to 1 earlier transaction". |
| payee-needs-updating | light | — | `after/ios/payee-needs-updating.png` | Rendered: Warehouse Club ("No transactions yet"), Default subcategory Warehouse club and "Needs updating: Warehouse club can't be chosen any more, so Groceries alone is filled in." |
| payee-needs-updating | dark | — | `after/ios/payee-needs-updating-dark.png` | Captured in this condition; the note on the light capture: Rendered: Warehouse Club ("No transactions yet"), Default subcategory Warehouse club and "Needs updating: Warehouse club can't be chosen any more, so Groceries alone is filled in." |
| payee-needs-updating | Arabic | — | `after/ios/payee-needs-updating-ar.png` | Captured in this condition; the note on the light capture: Rendered: Warehouse Club ("No transactions yet"), Default subcategory Warehouse club and "Needs updating: Warehouse club can't be chosen any more, so Groceries alone is filled in." |
| payee-needs-updating | large text | — | `after/ios/payee-needs-updating-large.png` | Rendered: Warehouse Club, No transactions yet, Default subcategory Warehouse club, and "Needs updating: Warehouse club can't be chosen any more, so Groceries alone is…". |
| payee-needs-updating | amounts hidden | — | `after/ios/payee-needs-updating-hidden.png` | Captured in this condition; the note on the light capture: Rendered: Warehouse Club ("No transactions yet"), Default subcategory Warehouse club and "Needs updating: Warehouse club can't be chosen any more, so Groceries alone is filled in." |
| payee-rule-child | light | — | `after/ios/payee-rule-child.png` | Rendered: the rule editor with Subcategory Espresso bar and "Keep the category instead". |
| payee-rule-child | dark | — | `after/ios/payee-rule-child-dark.png` | Captured in this condition; the note on the light capture: Rendered: the rule editor with Subcategory Espresso bar and "Keep the category instead". |
| payee-rule-child | Arabic | — | `after/ios/payee-rule-child-ar.png` | Captured in this condition; the note on the light capture: Rendered: the rule editor with Subcategory Espresso bar and "Keep the category instead". |
| payee-rule-child | large text | — | `after/ios/payee-rule-child-large.png` | Captured in this condition; the note on the light capture: Rendered: the rule editor with Subcategory Espresso bar and "Keep the category instead". |
| payee-rule-child | amounts hidden | — | `after/ios/payee-rule-child-hidden.png` | Captured in this condition; the note on the light capture: Rendered: the rule editor with Subcategory Espresso bar and "Keep the category instead". |
| payee-rule-editor | light | `reference/ios/payee-rule-editor.png` | `after/ios/payee-rule-editor.png` | Captured; not reviewed one by one. |
| payee-rules-apply | light | — | `after/ios/payee-rules-apply.png` | Rendered: the banner "The rules would rename or categorize 2 transactions you already have. Apply". |
| payee-rules-apply | dark | — | `after/ios/payee-rules-apply-dark.png` | Captured in this condition; the note on the light capture: Rendered: the banner "The rules would rename or categorize 2 transactions you already have. Apply". |
| payee-rules-apply | Arabic | — | `after/ios/payee-rules-apply-ar.png` | Captured in this condition; the note on the light capture: Rendered: the banner "The rules would rename or categorize 2 transactions you already have. Apply". |
| payee-rules-apply | large text | — | `after/ios/payee-rules-apply-large.png` | Captured in this condition; the note on the light capture: Rendered: the banner "The rules would rename or categorize 2 transactions you already have. Apply". |
| payee-rules-apply | amounts hidden | — | `after/ios/payee-rules-apply-hidden.png` | Captured in this condition; the note on the light capture: Rendered: the banner "The rules would rename or categorize 2 transactions you already have. Apply". |
| payees | light | `reference/ios/payees.png` | `after/ios/payees.png` | Captured; not reviewed one by one. |
| payees-rules | light | `reference/ios/payees-rules.png` | `after/ios/payees-rules.png` | Captured; not reviewed one by one. |
| pinned-month-categories | light | — | `after/ios/pinned-month-categories.png` | Rendered: October 2026 pinned on Over time; Spending by category is headed October 2026. |
| pinned-month-categories | dark | — | `after/ios/pinned-month-categories-dark.png` | Captured in this condition; the note on the light capture: Rendered: October 2026 pinned on Over time; Spending by category is headed October 2026. |
| pinned-month-categories | Arabic | — | `after/ios/pinned-month-categories-ar.png` | Captured in this condition; the note on the light capture: Rendered: October 2026 pinned on Over time; Spending by category is headed October 2026. |
| pinned-month-categories | large text | — | `after/ios/pinned-month-categories-large.png` | Captured in this condition; the note on the light capture: Rendered: October 2026 pinned on Over time; Spending by category is headed October 2026. |
| quick-assign-limit | light | — | `after/ios/quick-assign-limit.png` | Rendered: the assign keypad on Electricity & Water. The "Only available money" choice doesn't show, because Unassigned covers the need in this state. |
| quick-assign-limit | dark | — | `after/ios/quick-assign-limit-dark.png` | Captured in this condition; the note on the light capture: Rendered: the assign keypad on Electricity & Water. The "Only available money" choice doesn't show, because Unassigned covers the need in this state. |
| quick-assign-limit | Arabic | — | `after/ios/quick-assign-limit-ar.png` | Captured in this condition; the note on the light capture: Rendered: the assign keypad on Electricity & Water. The "Only available money" choice doesn't show, because Unassigned covers the need in this state. |
| quick-assign-limit | large text | — | `after/ios/quick-assign-limit-large.png` | Captured in this condition; the note on the light capture: Rendered: the assign keypad on Electricity & Water. The "Only available money" choice doesn't show, because Unassigned covers the need in this state. |
| quick-assign-limit | amounts hidden | — | `after/ios/quick-assign-limit-hidden.png` | Captured in this condition; the note on the light capture: Rendered: the assign keypad on Electricity & Water. The "Only available money" choice doesn't show, because Unassigned covers the need in this state. |
| quick-assign-limit-unassigned | light | — | `after/ios/quick-assign-limit-unassigned.png` | Rendered: the Underfunded preview, which assigns $304.55 to 4 categories (Unassigned $1,196.50 → $891.95). The limit toggle doesn't show, because Unassigned covers it. |
| quick-assign-limit-unassigned | dark | — | `after/ios/quick-assign-limit-unassigned-dark.png` | Captured in this condition; the note on the light capture: Rendered: the Underfunded preview, which assigns $304.55 to 4 categories (Unassigned $1,196.50 → $891.95). The limit toggle doesn't show, because Unassigned covers it. |
| quick-assign-limit-unassigned | Arabic | — | `after/ios/quick-assign-limit-unassigned-ar.png` | Captured in this condition; the note on the light capture: Rendered: the Underfunded preview, which assigns $304.55 to 4 categories (Unassigned $1,196.50 → $891.95). The limit toggle doesn't show, because Unassigned covers it. |
| quick-assign-limit-unassigned | large text | — | `after/ios/quick-assign-limit-unassigned-large.png` | Captured in this condition; the note on the light capture: Rendered: the Underfunded preview, which assigns $304.55 to 4 categories (Unassigned $1,196.50 → $891.95). The limit toggle doesn't show, because Unassigned covers it. |
| quick-assign-limit-unassigned | amounts hidden | — | `after/ios/quick-assign-limit-unassigned-hidden.png` | Captured in this condition; the note on the light capture: Rendered: the Underfunded preview, which assigns $304.55 to 4 categories (Unassigned $1,196.50 → $891.95). The limit toggle doesn't show, because Unassigned covers it. |
| quick-assign-modes | light | `reference/ios/quick-assign-modes.png` | `after/ios/quick-assign-modes.png` | Rendered: the Unassigned sheet scrolled to Quick assign. The scroll stops a row lower than the reference's. |
| quick-assign-preview | light | `reference/ios/quick-assign-preview.png` | `after/ios/quick-assign-preview.png` | Rendered; matches the reference. |
| quick-assign-unassigned | light | `reference/ios/quick-assign-unassigned.png` | `after/ios/quick-assign-unassigned.png` | Captured; not reviewed one by one. |
| real-amounts-prompt | light | — | `after/ios/real-amounts-prompt.png` | Captured; not reviewed one by one. |
| reconcile | light | `reference/ios/reconcile.png` | `after/ios/reconcile.png` | Captured; not reviewed one by one. |
| register-child-filter | light | — | `after/ios/register-child-filter.png` | Rendered: the title "Groceries › Produce" with the 1–31 Dec chip and Clear. The potluck split's chips shorten to "Gro…" "Gro…" "+1". |
| register-child-filter | dark | — | `after/ios/register-child-filter-dark.png` | Captured in this condition; the note on the light capture: Rendered: the title "Groceries › Produce" with the 1–31 Dec chip and Clear. The potluck split's chips shorten to "Gro…" "Gro…" "+1". |
| register-child-filter | large text | — | `after/ios/register-child-filter-large.png` | Captured in this condition; the note on the light capture: Rendered: the title "Groceries › Produce" with the 1–31 Dec chip and Clear. The potluck split's chips shorten to "Gro…" "Gro…" "+1". |
| register-child-filter | amounts hidden | — | `after/ios/register-child-filter-hidden.png` | Captured in this condition; the note on the light capture: Rendered: the title "Groceries › Produce" with the 1–31 Dec chip and Clear. The potluck split's chips shorten to "Gro…" "Gro…" "+1". |
| register-filters | light | `reference/ios/register-filters.png` | `after/ios/register-filters.png` | Captured; not reviewed one by one. |
| register-paths | light | — | `after/ios/register-paths.png` | Rendered: "Coffee & Cafés › Espresso bar" and "Groceries › Pantry staples" chips; the potluck split's chips shorten to "Gro… Gro… +1". |
| register-paths | dark | — | `after/ios/register-paths-dark.png` | Captured in this condition; the note on the light capture: Rendered: "Coffee & Cafés › Espresso bar" and "Groceries › Pantry staples" chips; the potluck split's chips shorten to "Gro… Gro… +1". |
| register-paths | Arabic | — | `after/ios/register-paths-ar.png` | Captured in this condition; the note on the light capture: Rendered: "Coffee & Cafés › Espresso bar" and "Groceries › Pantry staples" chips; the potluck split's chips shorten to "Gro… Gro… +1". |
| register-paths | large text | — | `after/ios/register-paths-large.png` | Captured in this condition; the note on the light capture: Rendered: "Coffee & Cafés › Espresso bar" and "Groceries › Pantry staples" chips; the potluck split's chips shorten to "Gro… Gro… +1". |
| register-paths | amounts hidden | — | `after/ios/register-paths-hidden.png` | Captured in this condition; the note on the light capture: Rendered: "Coffee & Cafés › Espresso bar" and "Groceries › Pantry staples" chips; the potluck split's chips shorten to "Gro… Gro… +1". |
| register-toolbar | light | `reference/ios/register-toolbar.png` | `after/ios/register-toolbar.png` | Captured; not reviewed one by one. |
| reimburse-by-child | light | — | `after/ios/reimburse-by-child.png` | Rendered on 07624262: Reimburse for the $96.00 receipt, "$48.00 of $96.00 reimbursed" with the potluck share, Full/Partial, +$48.00, then Money in with Into account as an ordinary row above Date. |
| reimburse-by-child | dark | — | `after/ios/reimburse-by-child-dark.png` | Captured in this condition; the note on the light capture: Rendered on 07624262: Reimburse for the $96.00 receipt, "$48.00 of $96.00 reimbursed" with the potluck share, Full/Partial, +$48.00, then Money in with Into account as an ordinary row above Date. |
| reimburse-by-child | large text | — | `after/ios/reimburse-by-child-large.png` | Captured in this condition; the note on the light capture: Rendered on 07624262: Reimburse for the $96.00 receipt, "$48.00 of $96.00 reimbursed" with the potluck share, Full/Partial, +$48.00, then Money in with Into account as an ordinary row above Date. |
| reimburse-sheet | light | `reference/ios/reimburse-sheet.png` | `after/ios/reimburse-sheet.png` | Rendered on 07624262: the amount (+$11.80) first, then Money in with Into account (Rewards Card) as an ordinary row above Date, From and Memo. The reference had a tinted Into account box above the Full/Partial choice. |
| report-balance-sheet | light | `reference/ios/report-balance-sheet.png` | `after/ios/report-balance-sheet.png` | Captured; not reviewed one by one. |
| report-balance-sheet | dark | `reference/ios/report-balance-sheet-dark.png` | `after/ios/report-balance-sheet-dark.png` | Captured; not reviewed one by one. |
| report-balance-sheet | Arabic | `reference/ios/report-balance-sheet-ar.png` | `after/ios/report-balance-sheet-ar.png` | Captured; not reviewed one by one. |
| report-forecast | light | `reference/ios/report-forecast.png` | `after/ios/report-forecast.png` | Captured; not reviewed one by one. |
| report-spending | light | `reference/ios/report-spending.png` | `after/ios/report-spending.png` | Captured; not reviewed one by one. |
| report-spending | dark | `reference/ios/report-spending-dark.png` | `after/ios/report-spending-dark.png` | Captured; not reviewed one by one. |
| report-spending | Arabic | `reference/ios/report-spending-ar.png` | `after/ios/report-spending-ar.png` | Captured; not reviewed one by one. |
| report-spending-drill | light | `reference/ios/report-spending-drill.png` | `after/ios/report-spending-drill.png` | Captured; not reviewed one by one. |
| report-spending-group | light | `reference/ios/report-spending-group.png` | `after/ios/report-spending-group.png` | Rendered; matches the reference. |
| report-subcategory-rows | light | — | `after/ios/report-subcategory-rows.png` | Rendered: Groceries, Subcategories (All transactions, Produce, Pantry staples, Household supplies), Export CSV and the rows. |
| report-subcategory-rows | dark | — | `after/ios/report-subcategory-rows-dark.png` | Captured in this condition; the note on the light capture: Rendered: Groceries, Subcategories (All transactions, Produce, Pantry staples, Household supplies), Export CSV and the rows. |
| report-subcategory-rows | Arabic | — | `after/ios/report-subcategory-rows-ar.png` | Captured in this condition; the note on the light capture: Rendered: Groceries, Subcategories (All transactions, Produce, Pantry staples, Household supplies), Export CSV and the rows. |
| report-subcategory-rows | amounts hidden | — | `after/ios/report-subcategory-rows-hidden.png` | Not rendered with amounts hidden on iPhone: the Spending report opened already by category, and the driver couldn't bring Groceries' row on screen to tap it. Light and dark are captured, and iPad has large text. |
| review-declined | light | — | `after/ios/review-declined.png` | Rendered: after Later, Edit account keeps the switch on and shows "Not saved. Your change is still here to try again." **Re-capture after storage and sync integration.** |
| saved-views-menu | light | — | `after/ios/saved-views-menu.png` | Rendered: the filter menu's Views submenu with Save view…. |
| saved-views-menu | dark | — | `after/ios/saved-views-menu-dark.png` | Captured in this condition; the note on the light capture: Rendered: the filter menu's Views submenu with Save view…. |
| saved-views-menu | Arabic | — | `after/ios/saved-views-menu-ar.png` | Captured in this condition; the note on the light capture: Rendered: the filter menu's Views submenu with Save view…. |
| saved-views-menu | large text | — | `after/ios/saved-views-menu-large.png` | Captured in this condition; the note on the light capture: Rendered: the filter menu's Views submenu with Save view…. |
| saved-views-menu | amounts hidden | — | `after/ios/saved-views-menu-hidden.png` | Captured in this condition; the note on the light capture: Rendered: the filter menu's Views submenu with Save view…. |
| saved-views-save | light | — | `after/ios/saved-views-save.png` | Rendered: the Save view name prompt. The simulator's first-keyboard tip ("Speed up your typing…") covers the keyboard; it isn't the app's. |
| saved-views-save | Arabic | — | `after/ios/saved-views-save-ar.png` | Captured in this condition; the note on the light capture: Rendered: the Save view name prompt. The simulator's first-keyboard tip ("Speed up your typing…") covers the keyboard; it isn't the app's. |
| schedule-editor | light | `reference/ios/schedule-editor.png` | `after/ios/schedule-editor.png` | Captured; not reviewed one by one. |
| schedules-list | light | `reference/ios/schedules-list.png` | `after/ios/schedules-list.png` | Captured; not reviewed one by one. |
| settings | light | `reference/ios/settings.png` | `after/ios/settings.png` | Rendered; matches the reference. |
| settings-privacy | light | — | `after/ios/settings-privacy.png` | Captured; not reviewed one by one. |
| settings-privacy | dark | — | `after/ios/settings-privacy-dark.png` | Captured; not reviewed one by one. |
| settings-privacy | Arabic | — | `after/ios/settings-privacy-ar.png` | Captured; not reviewed one by one. |
| settings-privacy | large text | — | `after/ios/settings-privacy-large.png` | Captured; not reviewed one by one. |
| settings-privacy | amounts hidden | — | `after/ios/settings-privacy-hidden.png` | Captured; not reviewed one by one. |
| shared-loan-category | light | — | `after/ios/shared-loan-category.png` | Rendered: Student & Personal Loans, $230.00 more needed by November 28th; Loan plan $400.00, Unpaid from earlier months $150.00, Minimum payment $335.00, Scheduled extra $65.00, "A minimum payment is past due." **Re-capture after 06 wave 2.** |
| subcategory-archived | light | — | `after/ios/subcategory-archived.png` | Rendered: "1 archived" opened to Warehouse club with its restore button. |
| subcategory-manager | light | — | `after/ios/subcategory-manager.png` | Rendered: four children of Groceries with rename and archive; the long farmers' market name wraps; New subcategory; "1 archived". |
| subcategory-manager | dark | — | `after/ios/subcategory-manager-dark.png` | Captured in this condition; the note on the light capture: Rendered: four children of Groceries with rename and archive; the long farmers' market name wraps; New subcategory; "1 archived". |
| subcategory-manager | large text | — | `after/ios/subcategory-manager-large.png` | Captured in this condition; the note on the light capture: Rendered: four children of Groceries with rename and archive; the long farmers' market name wraps; New subcategory; "1 archived". |
| subcategory-manager | amounts hidden | — | `after/ios/subcategory-manager-hidden.png` | Captured in this condition; the note on the light capture: Rendered: four children of Groceries with rename and archive; the long farmers' market name wraps; New subcategory; "1 archived". |
| sync | light | `reference/ios/sync.png` | `after/ios/sync.png` | Rendered; matches the reference. |
| target-forecast-treatment | light | — | `after/ios/target-forecast-treatment.png` | Rendered: Edit target scrolled to Forecast treatment (Everyday spending) with its explanation. |
| target-forecast-treatment | dark | — | `after/ios/target-forecast-treatment-dark.png` | Captured in this condition; the note on the light capture: Rendered: Edit target scrolled to Forecast treatment (Everyday spending) with its explanation. |
| target-forecast-treatment | large text | — | `after/ios/target-forecast-treatment-large.png` | Captured in this condition; the note on the light capture: Rendered: Edit target scrolled to Forecast treatment (Everyday spending) with its explanation. |
| target-forecast-treatment | amounts hidden | — | `after/ios/target-forecast-treatment-hidden.png` | Captured in this condition; the note on the light capture: Rendered: Edit target scrolled to Forecast treatment (Everyday spending) with its explanation. |
| transaction-editor | light | `reference/ios/transaction-editor.png` | `after/ios/transaction-editor.png` | Captured; not reviewed one by one. |
| transaction-editor | dark | `reference/ios/transaction-editor-dark.png` | `after/ios/transaction-editor-dark.png` | Captured; not reviewed one by one. |
| transaction-editor | Arabic | `reference/ios/transaction-editor-ar.png` | `after/ios/transaction-editor-ar.png` | Captured; not reviewed one by one. |
| transaction-editor-existing | light | `reference/ios/transaction-editor-existing.png` | `after/ios/transaction-editor-existing.png` | Captured; not reviewed one by one. |
| transaction-split-lines | light | `reference/ios/transaction-split-lines.png` | `after/ios/transaction-split-lines.png` | Captured; not reviewed one by one. |
| widget-settings | light | `reference/ios/widget-settings.png` | `after/ios/widget-settings.png` | Captured; not reviewed one by one. |
| widget-settings-due-within | light | — | `after/ios/widget-settings-due-within.png` | Captured; not reviewed one by one. |
| widget-settings-due-within | dark | — | `after/ios/widget-settings-due-within-dark.png` | Captured; not reviewed one by one. |
| widget-settings-due-within | Arabic | — | `after/ios/widget-settings-due-within-ar.png` | Captured; not reviewed one by one. |
| widget-settings-due-within | large text | — | `after/ios/widget-settings-due-within-large.png` | Captured; not reviewed one by one. |
| widget-settings-due-within | amounts hidden | — | `after/ios/widget-settings-due-within-hidden.png` | Captured; not reviewed one by one. |
| activity-by-child | Arabic | — | **not rendered** | Not rendered in Arabic on iPhone: after the scroll to the row, the tap on it folded its group instead (the Arabic rows are taller and the row stops under the pinned group header), so the sheet never opened. The same surface in Arabic is in `after/ipad/activity-by-child-ar.png`. |
| report-subcategory-rows | large text | — | **not rendered** | Not rendered with large text on iPhone: the Spending report opened already by category, and the driver couldn't bring Groceries' row on screen to tap it. Light and dark are captured, and iPad has large text. |
| subcategory-manager | Arabic | — | **not rendered** | Not rendered in Arabic on iPhone: after the scroll to the row, the tap on it folded its group instead (the Arabic rows are taller and the row stops under the pinned group header), so the sheet never opened. The same surface in Arabic is in `after/ipad/subcategory-manager-ar.png`. |

### iPad Pro 13-inch, iOS 27

| Surface | Condition | Reference | After | Notes |
|---|---|---|---|---|
| account-balance-mode | light | — | `after/ipad/account-balance-mode.png` | Rendered: Add account with Credit card chosen: Current balance and the Money owed / Positive balance switch, Credit limit. |
| account-balance-mode | dark | — | `after/ipad/account-balance-mode-dark.png` | Captured in this condition; the note on the light capture: Rendered: Add account with Credit card chosen: Current balance and the Money owed / Positive balance switch, Credit limit. |
| account-balance-mode | Arabic | — | `after/ipad/account-balance-mode-ar.png` | Captured in this condition; the note on the light capture: Rendered: Add account with Credit card chosen: Current balance and the Money owed / Positive balance switch, Credit limit. |
| account-balance-mode | large text | — | `after/ipad/account-balance-mode-large.png` | Captured in this condition; the note on the light capture: Rendered: Add account with Credit card chosen: Current balance and the Money owed / Positive balance switch, Credit limit. |
| account-create | light | `reference/ipad/account-create.png` | `after/ipad/account-create.png` | Rendered on 07624262; layout and figures match the reference. |
| account-impact-confirm | light | — | `after/ipad/account-impact-confirm.png` | Rendered: "Close Everyday Checking?" as a popover; it ends "Loans: 3". |
| account-impact-confirm | dark | — | `after/ipad/account-impact-confirm-dark.png` | Captured in this condition; the note on the light capture: Rendered: "Close Everyday Checking?" as a popover; it ends "Loans: 3". |
| account-impact-confirm | Arabic | — | `after/ipad/account-impact-confirm-ar.png` | Captured in this condition; the note on the light capture: Rendered: "Close Everyday Checking?" as a popover; it ends "Loans: 3". |
| account-impact-confirm | large text | — | `after/ipad/account-impact-confirm-large.png` | Captured in this condition; the note on the light capture: Rendered: "Close Everyday Checking?" as a popover; it ends "Loans: 3". |
| accounts-list | light | `reference/ipad/accounts-list.png` | `after/ipad/accounts-list.png` | Rendered on 07624262; layout and figures match the reference. |
| accounts-list-rules | light | — | `after/ipad/accounts-list-rules.png` | Rendered: Cash, Credit and Tracking sections, the three loans under Tracking. |
| accounts-list-rules | dark | — | `after/ipad/accounts-list-rules-dark.png` | Captured in this condition; the note on the light capture: Rendered: Cash, Credit and Tracking sections, the three loans under Tracking. |
| accounts-list-rules | Arabic | — | `after/ipad/accounts-list-rules-ar.png` | Captured in this condition; the note on the light capture: Rendered: Cash, Credit and Tracking sections, the three loans under Tracking. |
| accounts-list-rules | large text | — | `after/ipad/accounts-list-rules-large.png` | Captured in this condition; the note on the light capture: Rendered: Cash, Credit and Tracking sections, the three loans under Tracking. |
| activity-by-child | light | — | `after/ipad/activity-by-child.png` | Rendered: the Groceries inspector with Spending by subcategory (Produce $195.00, Pantry staples $157.00, Household supplies $6.00). |
| activity-by-child | dark | — | `after/ipad/activity-by-child-dark.png` | Captured in this condition; the note on the light capture: Rendered: the Groceries inspector with Spending by subcategory (Produce $195.00, Pantry staples $157.00, Household supplies $6.00). |
| activity-by-child | Arabic | — | `after/ipad/activity-by-child-ar.png` | Captured in this condition; the note on the light capture: Rendered: the Groceries inspector with Spending by subcategory (Produce $195.00, Pantry staples $157.00, Household supplies $6.00). |
| activity-by-child | large text | — | `after/ipad/activity-by-child-large.png` | Captured in this condition; the note on the light capture: Rendered: the Groceries inspector with Spending by subcategory (Produce $195.00, Pantry staples $157.00, Household supplies $6.00). |
| balance-sheet-loans | light | — | `after/ipad/balance-sheet-loans.png` | Rendered: Liabilities with Loans $24,643.92. **Re-capture after 06 wave 2.** |
| bank-import-review | light | `reference/ipad/bank-import-review.png` | `after/ipad/bank-import-review.png` | Rendered (reference seed): Review import of statement.csv with four rows to add as new transactions. |
| bank-review-suggestion | light | — | `after/ipad/bank-review-suggestion.png` | Rendered: Review import of the release statement: ACME HARDWARE SUPPLY "Same amount, another payee: choose the matching transaction, or add it as new", OAKWOOD APARTMENTS suggested to match, MOBILE PHONE PLAN to add. |
| bank-review-suggestion | dark | — | `after/ipad/bank-review-suggestion-dark.png` | Captured in this condition; the note on the light capture: Rendered: Review import of the release statement: ACME HARDWARE SUPPLY "Same amount, another payee: choose the matching transaction, or add it as new", OAKWOOD APARTMENTS suggested to match, MOBILE PHONE PLAN to add. |
| bank-review-suggestion | Arabic | — | `after/ipad/bank-review-suggestion-ar.png` | Captured in this condition; the note on the light capture: Rendered: Review import of the release statement: ACME HARDWARE SUPPLY "Same amount, another payee: choose the matching transaction, or add it as new", OAKWOOD APARTMENTS suggested to match, MOBILE PHONE PLAN to add. |
| bank-review-suggestion | large text | — | `after/ipad/bank-review-suggestion-large.png` | Captured in this condition; the note on the light capture: Rendered: Review import of the release statement: ACME HARDWARE SUPPLY "Same amount, another payee: choose the matching transaction, or add it as new", OAKWOOD APARTMENTS suggested to match, MOBILE PHONE PLAN to add. |
| budget-overview | light | — | `after/ipad/budget-overview.png` | Rendered: the budget with Uncategorized "Needs a category" and the review banner. |
| budget-overview | dark | — | `after/ipad/budget-overview-dark.png` | Captured in this condition; the note on the light capture: Rendered: the budget with Uncategorized "Needs a category" and the review banner. |
| budget-overview | Arabic | — | `after/ipad/budget-overview-ar.png` | Captured in this condition; the note on the light capture: Rendered: the budget with Uncategorized "Needs a category" and the review banner. |
| budget-overview | large text | — | `after/ipad/budget-overview-large.png` | Captured in this condition; the note on the light capture: Rendered: the budget with Uncategorized "Needs a category" and the review banner. |
| budget-page | light | `reference/ipad/budget-page.png` | `after/ipad/budget-page.png` | Rendered on 07624262; layout and figures match the reference. |
| card-payment | light | `reference/ipad/card-payment.png` | `after/ipad/card-payment.png` | Rendered on 07624262; layout and figures match the reference. |
| category-delete-replacement | light | — | `after/ipad/category-delete-replacement.png` | Rendered: Delete category for Snacks in the inspector: "It has 2 transactions, its assigned money.", Before and after headed **"January"**, and Delete this category and move its history. |
| category-delete-replacement | dark | — | `after/ipad/category-delete-replacement-dark.png` | Captured in this condition; the note on the light capture: Rendered: Delete category for Snacks in the inspector: "It has 2 transactions, its assigned money.", Before and after headed **"January"**, and Delete this category and move its history. |
| category-delete-replacement | Arabic | — | `after/ipad/category-delete-replacement-ar.png` | Captured in this condition; the note on the light capture: Rendered: Delete category for Snacks in the inspector: "It has 2 transactions, its assigned money.", Before and after headed **"January"**, and Delete this category and move its history. |
| category-delete-replacement | large text | — | `after/ipad/category-delete-replacement-large.png` | Captured in this condition; the note on the light capture: Rendered: Delete category for Snacks in the inspector: "It has 2 transactions, its assigned money.", Before and after headed **"January"**, and Delete this category and move its history. |
| category-picker-children | light | — | `after/ipad/category-picker-children.png` | Rendered: the category picker with Groceries expanded (Produce, Pantry staples, Household supplies, the long Organic… name on one line). |
| category-picker-children | dark | — | `after/ipad/category-picker-children-dark.png` | Captured in this condition; the note on the light capture: Rendered: the category picker with Groceries expanded (Produce, Pantry staples, Household supplies, the long Organic… name on one line). |
| category-picker-children | Arabic | — | `after/ipad/category-picker-children-ar.png` | Rendered: the category picker in Arabic with المقاضي expanded to its subcategories. |
| category-picker-children | large text | — | `after/ipad/category-picker-children-large.png` | Captured in this condition; the note on the light capture: Rendered: the category picker with Groceries expanded (Produce, Pantry staples, Household supplies, the long Organic… name on one line). |
| category-sheet-loan | light | `reference/ipad/category-sheet-loan.png` | `after/ipad/category-sheet-loan.png` | Rendered (reference seed). New since the reference: a "Set up payoff plan" row between Loan details & payoff and Use this payment as the target. |
| category-target-editor | light | `reference/ipad/category-target-editor.png` | `after/ipad/category-target-editor.png` | Rendered. New since the reference: the Forecast treatment row (Automatic: Everyday spending) and its explanation. |
| editor-split-children | light | — | `after/ipad/editor-split-children.png` | Rendered: Edit transaction for Potluck share +$48.00, fully split across Groceries › Produce, › Pantry staples and › Household supplies. |
| editor-split-children | dark | — | `after/ipad/editor-split-children-dark.png` | Captured in this condition; the note on the light capture: Rendered: Edit transaction for Potluck share +$48.00, fully split across Groceries › Produce, › Pantry staples and › Household supplies. |
| editor-split-children | Arabic | — | `after/ipad/editor-split-children-ar.png` | Captured in this condition; the note on the light capture: Rendered: Edit transaction for Potluck share +$48.00, fully split across Groceries › Produce, › Pantry staples and › Household supplies. |
| editor-split-children | large text | — | `after/ipad/editor-split-children-large.png` | Captured in this condition; the note on the light capture: Rendered: Edit transaction for Potluck share +$48.00, fully split across Groceries › Produce, › Pantry staples and › Household supplies. |
| forecast-planned-loan-row | light | — | `after/ipad/forecast-planned-loan-row.png` | Rendered: Forecast with Due now (Personal Loan, Car Payment, Mobile phone plan) and Coming up, where "Personal Loan · planned loan payment" is named but the Auto Loan and Student Loan transfers read **"No payee"**. **Re-capture after 06 wave 2.** |
| loan-category-section | light | — | `after/ipad/loan-category-section.png` | Rendered: Car Payment in the inspector: Upcoming, Loan plan $320.00, Minimum payment, the past-due note, Pays Auto Loan (Still owed $8,043.92) and Loan details & payoff. **Re-capture after 06 wave 2.** |
| loan-compare | light | — | `after/ipad/loan-compare.png` | Rendered: Compare debts, Highest rate first / Smallest balance first, the three loans in order. **Re-capture after 06 wave 2.** |
| loan-details-planner | light | — | `after/ipad/loan-details-planner.png` | Rendered: Loan · Auto Loan as a form sheet: the figures, "Late: $320.00 was due 12/05/2026", Record payment, and Needs a look with the 10/05/2026 interest, and the 12/05/2026 and **01/05/2027** transfers "hasn't been recorded yet". **Re-capture after 06 wave 2.** |
| loan-header | light | — | `after/ipad/loan-header.png` | Rendered: Auto Loan register header with Owed $8,083.45, Paid off Feb 2029, the late note, Needs a look, Record payment and Loan details & payoff. **Re-capture after 06 wave 2.** |
| loan-list-planner | light | — | `after/ipad/loan-list-planner.png` | Rendered: Loan planner: Owed on 3 loans $24,643.92 and Compare debts. **Re-capture after 06 wave 2.** |
| loan-plan-form | light | — | `after/ipad/loan-plan-form.png` | Rendered: Edit plan as a form sheet (First due date, Pay, Set the money aside in Car Payment, Pay from, Monthly transfer, Pause transfers, "Paid off February 2029: 27 payments…"). **Re-capture after 06 wave 2.** |
| loan-planner | light | `reference/ipad/loan-planner.png` | `after/ipad/loan-planner.png` | Rendered: Loan planner with the Auto Loan only (the reference seed has one loan), as in the reference. |
| loan-register-header | light | `reference/ipad/loan-register-header.png` | `after/ipad/loan-register-header.png` | Rendered; Owed, Rate and Payment match the reference. Paid off reads Mar 2029 (see finding 5). |
| payee-default-pair | light | — | `after/ipad/payee-default-pair.png` | Rendered: the Neighborhood Market payee sheet with Default category Groceries and Default subcategory Produce. |
| payee-default-pair | dark | — | `after/ipad/payee-default-pair-dark.png` | Captured in this condition; the note on the light capture: Rendered: the Neighborhood Market payee sheet with Default category Groceries and Default subcategory Produce. |
| payee-default-pair | Arabic | — | `after/ipad/payee-default-pair-ar.png` | Captured in this condition; the note on the light capture: Rendered: the Neighborhood Market payee sheet with Default category Groceries and Default subcategory Produce. |
| payee-default-pair | large text | — | `after/ipad/payee-default-pair-large.png` | Captured in this condition; the note on the light capture: Rendered: the Neighborhood Market payee sheet with Default category Groceries and Default subcategory Produce. |
| payee-rules-apply | light | — | `after/ipad/payee-rules-apply.png` | Rendered: Import rules (6) with "The rules would rename or categorize 2 transactions you already have." and Apply. |
| payee-rules-apply | dark | — | `after/ipad/payee-rules-apply-dark.png` | Captured in this condition; the note on the light capture: Rendered: Import rules (6) with "The rules would rename or categorize 2 transactions you already have." and Apply. |
| payee-rules-apply | Arabic | — | `after/ipad/payee-rules-apply-ar.png` | Captured in this condition; the note on the light capture: Rendered: Import rules (6) with "The rules would rename or categorize 2 transactions you already have." and Apply. |
| payee-rules-apply | large text | — | `after/ipad/payee-rules-apply-large.png` | Captured in this condition; the note on the light capture: Rendered: Import rules (6) with "The rules would rename or categorize 2 transactions you already have." and Apply. |
| payees | light | `reference/ipad/payees.png` | `after/ipad/payees.png` | Rendered on 07624262; layout and figures match the reference. |
| quick-assign-unassigned | light | `reference/ipad/quick-assign-unassigned.png` | `after/ipad/quick-assign-unassigned.png` | Rendered on 07624262; layout and figures match the reference. |
| register-filters | light | `reference/ipad/register-filters.png` | `after/ipad/register-filters.png` | Rendered on 07624262; layout and figures match the reference. |
| register-paths | light | — | `after/ipad/register-paths.png` | Rendered: the register with category paths (Coffee & Cafés › Espresso bar, Groceries › Pantry staples) and the split chips "Groc… Groc… +1" on Potluck share. |
| register-paths | dark | — | `after/ipad/register-paths-dark.png` | Captured in this condition; the note on the light capture: Rendered: the register with category paths (Coffee & Cafés › Espresso bar, Groceries › Pantry staples) and the split chips "Groc… Groc… +1" on Potluck share. |
| register-paths | Arabic | — | `after/ipad/register-paths-ar.png` | Captured in this condition; the note on the light capture: Rendered: the register with category paths (Coffee & Cafés › Espresso bar, Groceries › Pantry staples) and the split chips "Groc… Groc… +1" on Potluck share. |
| register-paths | large text | — | `after/ipad/register-paths-large.png` | Captured in this condition; the note on the light capture: Rendered: the register with category paths (Coffee & Cafés › Espresso bar, Groceries › Pantry staples) and the split chips "Groc… Groc… +1" on Potluck share. |
| register-toolbar | light | `reference/ipad/register-toolbar.png` | `after/ipad/register-toolbar.png` | Rendered on 07624262; layout and figures match the reference. |
| reimburse-by-child | light | — | `after/ipad/reimburse-by-child.png` | Rendered: Reimburse for Greenleaf Grocers -$96.00: $48.00 of $96.00 reimbursed by Potluck share, Full / Partial, +$48.00. |
| reimburse-by-child | dark | — | `after/ipad/reimburse-by-child-dark.png` | Captured in this condition; the note on the light capture: Rendered: Reimburse for Greenleaf Grocers -$96.00: $48.00 of $96.00 reimbursed by Potluck share, Full / Partial, +$48.00. |
| reimburse-sheet | light | `reference/ipad/reimburse-sheet.png` | `after/ipad/reimburse-sheet.png` | Rendered: the redesigned Reimburse sheet (Morning Roasters -$11.80, How much came back? Full / Partial, +$11.80, Money in: Rewards Card). The reference shows the earlier design. |
| report-balance-sheet | light | `reference/ipad/report-balance-sheet.png` | `after/ipad/report-balance-sheet.png` | Rendered on 07624262; layout and figures match the reference. |
| report-forecast | light | `reference/ipad/report-forecast.png` | `after/ipad/report-forecast.png` | Rendered on 07624262; layout and figures match the reference. |
| report-spending | light | `reference/ipad/report-spending.png` | `after/ipad/report-spending.png` | Rendered on 07624262; layout and figures match the reference. |
| report-subcategory-rows | light | — | `after/ipad/report-subcategory-rows.png` | Captured; not reviewed one by one. |
| report-subcategory-rows | dark | — | `after/ipad/report-subcategory-rows-dark.png` | Rendered: the same in dark. |
| report-subcategory-rows | Arabic | — | `after/ipad/report-subcategory-rows-ar.png` | Captured; not reviewed one by one. |
| report-subcategory-rows | large text | — | `after/ipad/report-subcategory-rows-large.png` | Rendered: Groceries' report with Subcategories (All transactions, Produce, Pantry staples, Household supplies) and its transactions. |
| schedules-list | light | `reference/ipad/schedules-list.png` | `after/ipad/schedules-list.png` | Rendered on 07624262; layout and figures match the reference. |
| settings | light | `reference/ipad/settings.png` | `after/ipad/settings.png` | Rendered on 07624262; layout and figures match the reference. |
| settings-privacy | light | — | `after/ipad/settings-privacy.png` | Rendered: Settings & data with Privacy & data at the bottom (Privacy & your data). |
| settings-privacy | dark | — | `after/ipad/settings-privacy-dark.png` | Captured in this condition; the note on the light capture: Rendered: Settings & data with Privacy & data at the bottom (Privacy & your data). |
| settings-privacy | Arabic | — | `after/ipad/settings-privacy-ar.png` | Captured in this condition; the note on the light capture: Rendered: Settings & data with Privacy & data at the bottom (Privacy & your data). |
| settings-privacy | large text | — | `after/ipad/settings-privacy-large.png` | Captured in this condition; the note on the light capture: Rendered: Settings & data with Privacy & data at the bottom (Privacy & your data). |
| subcategory-manager | light | — | `after/ipad/subcategory-manager.png` | Rendered: the Groceries inspector's Subcategories page: four children with rename and archive, New subcategory, "1 archived". |
| subcategory-manager | dark | — | `after/ipad/subcategory-manager-dark.png` | Captured in this condition; the note on the light capture: Rendered: the Groceries inspector's Subcategories page: four children with rename and archive, New subcategory, "1 archived". |
| subcategory-manager | Arabic | — | `after/ipad/subcategory-manager-ar.png` | Captured in this condition; the note on the light capture: Rendered: the Groceries inspector's Subcategories page: four children with rename and archive, New subcategory, "1 archived". |
| target-forecast-treatment | light | — | `after/ipad/target-forecast-treatment.png` | Captured; not reviewed one by one. |
| target-forecast-treatment | dark | — | `after/ipad/target-forecast-treatment-dark.png` | Captured; not reviewed one by one. |
| target-forecast-treatment | Arabic | — | `after/ipad/target-forecast-treatment-ar.png` | Rendered (re-run with the Arabic label fix): the target editor in the right-hand inspector with Forecast treatment set to الإنفاق المعتاد. **The explanation under it is in English** ("Automatic counts it as everyday spending…"): its strings have no catalog entry. |
| target-forecast-treatment | large text | — | `after/ipad/target-forecast-treatment-large.png` | Captured; not reviewed one by one. |
| transaction-editor | light | `reference/ipad/transaction-editor.png` | `after/ipad/transaction-editor.png` | Rendered on 07624262; layout and figures match the reference. |

### Android phone (urbudget_phone emulator)

| Surface | Condition | Reference | After | Notes |
|---|---|---|---|---|
| account-create | light | `reference/android/account-create.png` | `after/android/account-create.png` | Rendered on 6c7e21a6; matches the reference. |
| account-impact-confirm | light | — | `after/android/account-impact-confirm.png` | Captured; not reviewed one by one. |
| account-menu | light | — | `after/android/account-menu.png` | Captured; not reviewed one by one. |
| account-menu | dark | — | `after/android/account-menu-dark.png` | Captured; not reviewed one by one. |
| account-protection-switch | light | — | `after/android/account-protection-switch.png` | Captured; not reviewed one by one. |
| account-protection-switch | dark | — | `after/android/account-protection-switch-dark.png` | Captured; not reviewed one by one. |
| accounts-list | light | `reference/android/accounts-list.png` | `after/android/accounts-list.png` | Rendered on 6c7e21a6; matches the reference. |
| accounts-list | dark | `reference/android/accounts-list-dark.png` | `after/android/accounts-list-dark.png` | Captured in this condition; the note on the light capture: Rendered on 6c7e21a6; matches the reference. |
| accounts-list | Arabic | `reference/android/accounts-list-ar.png` | `after/android/accounts-list-ar.png` | Captured in this condition; the note on the light capture: Rendered on 6c7e21a6; matches the reference. |
| accounts-list-rules | light | — | `after/android/accounts-list-rules.png` | Captured; not reviewed one by one. |
| accounts-list-rules | dark | — | `after/android/accounts-list-rules-dark.png` | Captured; not reviewed one by one. |
| activity-by-child | light | — | `after/android/activity-by-child.png` | Rendered: Groceries' sheet with Spending by subcategory (Spending $358.00, Produce $195.00, Pantry staples $157.00, Household supplies $6.00). |
| activity-by-child | dark | — | `after/android/activity-by-child-dark.png` | Captured in this condition; the note on the light capture: Rendered: Groceries' sheet with Spending by subcategory (Spending $358.00, Produce $195.00, Pantry staples $157.00, Household supplies $6.00). |
| balance-sheet-loan-row | light | — | `after/android/balance-sheet-loan-row.png` | Rendered: the Auto Loan row's sheet: Open register, Loan details & payoff, Record payment. **Re-capture after 06 wave 2.** |
| balance-sheet-loans | light | — | `after/android/balance-sheet-loans.png` | Rendered: Liabilities with Loans $24,643.92 opened to Auto Loan, Student Loan and Personal Loan. **Re-capture after 06 wave 2.** |
| budget-actions-menu | light | — | `after/android/budget-actions-menu.png` | Rendered: the budget menu with Undo, Redo, Hide amounts, Budgets, Settings & data. |
| budget-actions-menu | dark | — | `after/android/budget-actions-menu-dark.png` | Captured in this condition; the note on the light capture: Rendered: the budget menu with Undo, Redo, Hide amounts, Budgets, Settings & data. |
| budget-overflow-menu | light | `reference/android/budget-overflow-menu.png` | `after/android/budget-overflow-menu.png` | Rendered. New since the reference: Hide amounts in the menu. |
| budget-overview | light | — | `after/android/budget-overview.png` | Rendered on 6c7e21a6: Unassigned $1,196.50, the needs-a-category banner, Uncategorized, Credit Card Payments and Monthly Bills. |
| budget-overview | dark | — | `after/android/budget-overview-dark.png` | Captured in this condition; the note on the light capture: Rendered on 6c7e21a6: Unassigned $1,196.50, the needs-a-category banner, Uncategorized, Credit Card Payments and Monthly Bills. |
| budget-page | light | `reference/android/budget-page.png` | `after/android/budget-page.png` | Rendered on 6c7e21a6; matches the reference. |
| budget-underfunded | light | `reference/android/budget-underfunded.png` | `after/android/budget-underfunded.png` | Rendered on 6c7e21a6; matches the reference. |
| budget-views-menu | light | `reference/android/budget-views-menu.png` | `after/android/budget-views-menu.png` | Rendered on 6c7e21a6; matches the reference. |
| card-payment | light | `reference/android/card-payment.png` | `after/android/card-payment.png` | Rendered on 6c7e21a6; matches the reference. |
| card-payment-sources | light | — | `after/android/card-payment-sources.png` | Captured; not reviewed one by one. |
| card-register | light | `reference/android/card-register.png` | `after/android/card-register.png` | Rendered on 6c7e21a6; matches the reference. |
| category-assign | light | `reference/android/category-assign.png` | `after/android/category-assign.png` | Rendered on 6c7e21a6; matches the reference. |
| category-delete | light | `reference/android/category-delete.png` | `after/android/category-delete.png` | Rendered. New since the reference: "It has 17 transactions, its assigned money." and a Before and after table (Ready to Assign $1,530.00 → $1,847.00, Overspending, Set aside for card payments $1,948.30 → $1,680.00) headed **"January 2027"** on 17 December. |
| category-delete-replacement | light | — | `after/android/category-delete-replacement.png` | Rendered: Delete category for Snacks: "It has 2 transactions, its assigned money.", Before and after headed **"January 2027"**, Delete this category and move its history. |
| category-delete-replacement | dark | — | `after/android/category-delete-replacement-dark.png` | Captured in this condition; the note on the light capture: Rendered: Delete category for Snacks: "It has 2 transactions, its assigned money.", Before and after headed **"January 2027"**, Delete this category and move its history. |
| category-details | light | `reference/android/category-details.png` | `after/android/category-details.png` | Rendered on 6c7e21a6; matches the reference. |
| category-menu | light | `reference/android/category-menu.png` | `after/android/category-menu.png` | Rendered; the menu matches the reference. The sheet behind now has a Subcategories row. |
| category-picker | light | `reference/android/category-picker.png` | `after/android/category-picker.png` | Rendered. The picker now opens from "New transaction" with Uncategorized ticked; the reference shows "Edit transaction" with Coffee & Cafés ticked. The scene opens a new transaction, as the reference script does. |
| category-picker-children | light | — | `after/android/category-picker-children.png` | Rendered: the category picker with Groceries expanded to its four subcategories. |
| category-picker-children | dark | — | `after/android/category-picker-children-dark.png` | Captured in this condition; the note on the light capture: Rendered: the category picker with Groceries expanded to its four subcategories. |
| category-sheet-loan | light | `reference/android/category-sheet-loan.png` | `after/android/category-sheet-loan.png` | Rendered. Changed: Paid off Feb 2029 → **Mar 2029**; Record payment / Open planner are replaced by "Set up payoff plan" and "Use this payment as target" (the reference seed has no payoff plan). |
| category-sheet-needs | light | `reference/android/category-sheet-needs.png` | `after/android/category-sheet-needs.png` | Rendered. The sheet now has a Subcategories row, and opens a little further down (Target 62% funded, $75.00 of $120.00). |
| category-sheet-needs | dark | `reference/android/category-sheet-needs-dark.png` | `after/android/category-sheet-needs-dark.png` | Captured in this condition; the note on the light capture: Rendered. The sheet now has a Subcategories row, and opens a little further down (Target 62% funded, $75.00 of $120.00). |
| category-sheet-needs | Arabic | `reference/android/category-sheet-needs-ar.png` | `after/android/category-sheet-needs-ar.png` | Captured in this condition; the note on the light capture: Rendered. The sheet now has a Subcategories row, and opens a little further down (Target 62% funded, $75.00 of $120.00). |
| category-target-editor | light | `reference/android/category-target-editor.png` | `after/android/category-target-editor.png` | Rendered on 6c7e21a6; matches the reference. |
| confirm-delete-transaction | light | `reference/android/confirm-delete-transaction.png` | `after/android/confirm-delete-transaction.png` | Rendered on 6c7e21a6; matches the reference. |
| edit-review-upgrade | light | — | `after/android/edit-review-upgrade.png` | Captured; not reviewed one by one. **Re-capture after storage and sync integration.** |
| editor-child | light | — | `after/android/editor-child.png` | Rendered: Edit transaction for Morning Roasters -$11.80 with Category Coffee & Cafés › Espresso bar. |
| editor-child | dark | — | `after/android/editor-child-dark.png` | Captured in this condition; the note on the light capture: Rendered: Edit transaction for Morning Roasters -$11.80 with Category Coffee & Cafés › Espresso bar. |
| editor-split-children | light | — | `after/android/editor-split-children.png` | Rendered: Edit transaction for Greenleaf Grocers -$96.00, fully split across Groceries › Produce, › Pantry staples, › Household supplies. |
| editor-split-children | dark | — | `after/android/editor-split-children-dark.png` | Captured in this condition; the note on the light capture: Rendered: Edit transaction for Greenleaf Grocers -$96.00, fully split across Groceries › Produce, › Pantry staples, › Household supplies. |
| forecast-due-now | light | — | `after/android/forecast-due-now.png` | Rendered: Due now: Personal Loan (due 11/28/2026), Car Payment (due 12/05/2026), Movie Streaming (due 12/14/2026), Mobile phone plan (due 12/16/2026), each "Counted on 12/18/2026"; Coming up below. **Re-capture after 06 wave 2.** |
| forecast-planned-loan-row | light | — | `after/android/forecast-planned-loan-row.png` | Captured; not reviewed one by one. **Re-capture after 06 wave 2.** |
| learn-checkin-reminder | light | — | `after/android/learn-checkin-reminder.png` | Captured; not reviewed one by one. **Re-capture after the help agent.** |
| learn-reminder | light | `reference/android/learn-reminder.png` | `after/android/learn-reminder.png` | Rendered on 6c7e21a6; matches the reference. |
| linked-target | light | — | `after/android/linked-target.png` | Captured; not reviewed one by one. **Re-capture after 06 wave 2.** |
| loan-category-section | light | — | `after/android/loan-category-section.png` | Rendered: Car Payment's sheet with Upcoming, Loan plan $320.00, Minimum payment, and Pays Auto Loan (Still owed $8,083.45, Paid off Feb 2029). **Re-capture after 06 wave 2.** |
| loan-details | light | `reference/android/loan-details.png` | `after/android/loan-details.png` | Rendered. The reference had the keypad up on Interest rate; this one shows Loan details with Interest rate, Monthly payment, Monthly fees, Payment category (Car Payment) and Rate changes (0), no keypad. |
| loan-header | light | — | `after/android/loan-header.png` | Rendered: Auto Loan: Owed $8,083.45, Paid off Feb 2029, "Late: $320.00 was due 12/05/2026…", Needs a look, Record payment, Payoff planner, Loan details. **Re-capture after 06 wave 2.** |
| loan-issues | light | — | `after/android/loan-issues.png` | Rendered: the Needs a look list: the 10/05/2026 interest (Add estimate, Waive the interest ($39.53)) and the transfers due 12/05/2026 and **01/05/2027** "hasn't been recorded yet". **Re-capture after 06 wave 2.** |
| loan-payment | light | `reference/android/loan-payment.png` | `after/android/loan-payment.png` | Rendered on 6c7e21a6; matches the reference. |
| loan-payment-planned | light | — | `after/android/loan-payment-planned.png` | Captured; not reviewed one by one. **Re-capture after 06 wave 2.** |
| loan-planner | light | `reference/android/loan-planner.png` | `after/android/loan-planner.png` | Rendered. Changed: "No payoff plan yet: these figures use the loan's details from next month." with Set up payoff plan, What if, and the current plan paid off **March 2029** (reference: February 2029). |
| loan-register-header | light | `reference/android/loan-register-header.png` | `after/android/loan-register-header.png` | Rendered; matches the reference except Paid off **Mar 2029** (reference Feb 2029). |
| payee-default-pair | light | — | `after/android/payee-default-pair.png` | Rendered: Neighborhood Market with Default category Groceries and Default subcategory Produce. |
| payee-default-pair | dark | — | `after/android/payee-default-pair-dark.png` | Captured in this condition; the note on the light capture: Rendered: Neighborhood Market with Default category Groceries and Default subcategory Produce. |
| payee-editor | light | `reference/android/payee-editor.png` | `after/android/payee-editor.png` | Rendered on 6c7e21a6; matches the reference. |
| payee-needs-updating | light | — | `after/android/payee-needs-updating.png` | Rendered: Warehouse Club, No transactions yet, Default subcategory Warehouse club, and "Needs updating: Warehouse club can't be chosen any more, so Groceries alone is filled in." |
| payee-needs-updating | dark | — | `after/android/payee-needs-updating-dark.png` | Captured in this condition; the note on the light capture: Rendered: Warehouse Club, No transactions yet, Default subcategory Warehouse club, and "Needs updating: Warehouse club can't be chosen any more, so Groceries alone is filled in." |
| payee-rule-child | light | — | `after/android/payee-rule-child.png` | Rendered: Import rule corner coffee → Corner Coffee, Coffee & Cafés › Espresso bar, "Applied to existing transactions, it would rename or categorize 1 transaction." |
| payee-rule-child | dark | — | `after/android/payee-rule-child-dark.png` | Captured in this condition; the note on the light capture: Rendered: Import rule corner coffee → Corner Coffee, Coffee & Cafés › Espresso bar, "Applied to existing transactions, it would rename or categorize 1 transaction." |
| payee-rule-editor | light | `reference/android/payee-rule-editor.png` | `after/android/payee-rule-editor.png` | Captured; not reviewed one by one. |
| payee-rules-apply | light | — | `after/android/payee-rules-apply.png` | Rendered: Import rules with "The rules would rename or categorize 2 transactions you already have." and Apply. |
| payee-rules-apply | dark | — | `after/android/payee-rules-apply-dark.png` | Captured in this condition; the note on the light capture: Rendered: Import rules with "The rules would rename or categorize 2 transactions you already have." and Apply. |
| payees | light | `reference/android/payees.png` | `after/android/payees.png` | Rendered on 6c7e21a6; matches the reference. |
| payees-rules-section | light | `reference/android/payees-rules-section.png` | `after/android/payees-rules-section.png` | Rendered on 6c7e21a6; matches the reference. |
| quick-assign-limit | light | — | `after/android/quick-assign-limit.png` | Rendered: Move money $45.00 from Unassigned to Coffee & Cafés. |
| quick-assign-limit | dark | — | `after/android/quick-assign-limit-dark.png` | Captured in this condition; the note on the light capture: Rendered: Move money $45.00 from Unassigned to Coffee & Cafés. |
| quick-assign-modes | light | `reference/android/quick-assign-modes.png` | `after/android/quick-assign-modes.png` | Rendered. The same scroll now stops with the month summary still on screen (Income this month, Assigned, Activity, Available, Targets & income) and Quick assign below it; in the reference Quick assign was at the top. The summary above Quick assign is the same as in quick-assign-unassigned, so this is the scroll position, not a change to the sheet. |
| quick-assign-preview | light | `reference/android/quick-assign-preview.png` | `after/android/quick-assign-preview.png` | Rendered on 6c7e21a6; matches the reference. |
| quick-assign-unassigned | light | `reference/android/quick-assign-unassigned.png` | `after/android/quick-assign-unassigned.png` | Rendered on 6c7e21a6; matches the reference. |
| reconcile | light | `reference/android/reconcile.png` | `after/android/reconcile.png` | Rendered on 6c7e21a6; matches the reference. |
| register-child-filter | light | — | `after/android/register-child-filter.png` | Rendered: the register filtered to Groceries › Produce for December: Potluck share, Greenleaf Grocers ("$48.00 reimbursed") and Neighborhood Market. The split chips read "…" "…" "+1". |
| register-child-filter | dark | — | `after/android/register-child-filter-dark.png` | Captured in this condition; the note on the light capture: Rendered: the register filtered to Groceries › Produce for December: Potluck share, Greenleaf Grocers ("$48.00 reimbursed") and Neighborhood Market. The split chips read "…" "…" "+1". |
| register-dates | light | `reference/android/register-dates.png` | `after/android/register-dates.png` | Rendered; matches the reference except the register's chips, which now include Views (saved views) after Dates. |
| register-filters | light | `reference/android/register-filters.png` | `after/android/register-filters.png` | Rendered; matches the reference except the register's chips, which now include Views (saved views) after Dates. |
| register-paths | light | — | `after/android/register-paths.png` | Rendered: Rewards Card register with category chips; Greenleaf Grocers' split chips read "Grocerie… Grocerie… +1". |
| register-paths | dark | — | `after/android/register-paths-dark.png` | Captured in this condition; the note on the light capture: Rendered: Rewards Card register with category chips; Greenleaf Grocers' split chips read "Grocerie… Grocerie… +1". |
| register-search-pills | light | `reference/android/register-search-pills.png` | `after/android/register-search-pills.png` | Rendered; matches the reference except the register's chips, which now include Views (saved views) after Dates. |
| register-toolbar | light | `reference/android/register-toolbar.png` | `after/android/register-toolbar.png` | Captured; not reviewed one by one. |
| reimburse-by-child | light | — | `after/android/reimburse-by-child.png` | Rendered: Reimburse for Greenleaf Grocers -$96.00: $48.00 of $96.00 reimbursed by Potluck share, Full / Partial, +$48.00, New deposit / Already recorded. |
| reimburse-by-child | dark | — | `after/android/reimburse-by-child-dark.png` | Captured in this condition; the note on the light capture: Rendered: Reimburse for Greenleaf Grocers -$96.00: $48.00 of $96.00 reimbursed by Potluck share, Full / Partial, +$48.00, New deposit / Already recorded. |
| reimburse-sheet | light | `reference/android/reimburse-sheet.png` | `after/android/reimburse-sheet.png` | Captured; not reviewed one by one. |
| report-balance-sheet | light | `reference/android/report-balance-sheet.png` | `after/android/report-balance-sheet.png` | Captured; not reviewed one by one. |
| report-forecast | light | `reference/android/report-forecast.png` | `after/android/report-forecast.png` | Captured; not reviewed one by one. |
| report-spending | light | `reference/android/report-spending.png` | `after/android/report-spending.png` | Captured; not reviewed one by one. |
| report-spending | dark | `reference/android/report-spending-dark.png` | `after/android/report-spending-dark.png` | Captured; not reviewed one by one. |
| report-spending | Arabic | `reference/android/report-spending-ar.png` | `after/android/report-spending-ar.png` | Captured; not reviewed one by one. |
| report-spending-group-selected | light | `reference/android/report-spending-group-selected.png` | `after/android/report-spending-group-selected.png` | Captured; not reviewed one by one. |
| report-subcategory-rows | light | — | `after/android/report-subcategory-rows.png` | Captured; not reviewed one by one. |
| report-subcategory-rows | dark | — | `after/android/report-subcategory-rows-dark.png` | Captured; not reviewed one by one. |
| reports-index | light | `reference/android/reports-index.png` | `after/android/reports-index.png` | Captured; not reviewed one by one. |
| saved-views | light | — | `after/android/saved-views.png` | Rendered: Saved views sheet: "No saved views yet…" and Save view. |
| saved-views | dark | — | `after/android/saved-views-dark.png` | Captured in this condition; the note on the light capture: Rendered: Saved views sheet: "No saved views yet…" and Save view. |
| schedule-editor | light | `reference/android/schedule-editor.png` | `after/android/schedule-editor.png` | Captured; not reviewed one by one. |
| schedules-list | light | `reference/android/schedules-list.png` | `after/android/schedules-list.png` | Captured; not reviewed one by one. |
| settings | light | `reference/android/settings.png` | `after/android/settings.png` | Captured; not reviewed one by one. |
| settings-privacy | light | — | `after/android/settings-privacy.png` | Captured; not reviewed one by one. |
| shared-loan-category | light | — | `after/android/shared-loan-category.png` | Rendered: Student & Personal Loans: Loan plan $400.00, Unpaid from earlier months $150.00, Minimum payment $335.00, Scheduled extra $65.00, "A minimum payment is past due.", Pays Student Loan (Next: $185.00 due 12/20/2026…) and Edit plan. **Re-capture after 06 wave 2.** |
| sms-review | light | `reference/android/sms-review.png` | `after/android/sms-review.png` | Captured; not reviewed one by one. |
| subcategory-archived | light | — | `after/android/subcategory-archived.png` | Rendered: the same with "1 archived" opened: Warehouse club with its restore control. |
| subcategory-manager | light | — | `after/android/subcategory-manager.png` | Rendered: Groceries' Subcategories sheet: four children with rename and archive, New subcategory, "1 archived". |
| subcategory-manager | dark | — | `after/android/subcategory-manager-dark.png` | Captured in this condition; the note on the light capture: Rendered: Groceries' Subcategories sheet: four children with rename and archive, New subcategory, "1 archived". |
| sync | light | `reference/android/sync.png` | `after/android/sync.png` | Captured; not reviewed one by one. |
| target-forecast-treatment | light | — | `after/android/target-forecast-treatment.png` | Rendered, but the scene stopped at the top of Edit target; Forecast treatment is further down. Re-run with a scroll to the bottom. |
| target-forecast-treatment | dark | — | `after/android/target-forecast-treatment-dark.png` | Captured in this condition; the note on the light capture: Rendered, but the scene stopped at the top of Edit target; Forecast treatment is further down. Re-run with a scroll to the bottom. |
| transaction-editor | light | `reference/android/transaction-editor.png` | `after/android/transaction-editor.png` | Captured; not reviewed one by one. |
| transaction-editor | dark | `reference/android/transaction-editor-dark.png` | `after/android/transaction-editor-dark.png` | Captured; not reviewed one by one. |
| transaction-editor | Arabic | `reference/android/transaction-editor-ar.png` | `after/android/transaction-editor-ar.png` | Captured; not reviewed one by one. |
| transaction-editor-existing | light | `reference/android/transaction-editor-existing.png` | `after/android/transaction-editor-existing.png` | Captured; not reviewed one by one. |
| transaction-split-lines | light | `reference/android/transaction-split-lines.png` | `after/android/transaction-split-lines.png` | Captured; not reviewed one by one. |
| widget-settings | light | `reference/android/widget-settings.png` | `after/android/widget-settings.png` | Captured; not reviewed one by one. |
| widget-settings-due-within | light | — | `after/android/widget-settings-due-within.png` | Captured; not reviewed one by one. |
| loan-compare | light | — | **not rendered** | Run failed: no 'Payoff planner' |
| loan-details-planned | light | — | **not rendered** | Run failed: no 'Loan details' |
| loan-plan-form | light | — | **not rendered** | Run failed: no 'Payoff planner' |
| loan-planner-plan | light | — | **not rendered** | Run failed: no 'Payoff planner' |
| loan-planner-planned | light | — | **not rendered** | Run failed: no 'Payoff planner' |
| pinned-month-categories | light | — | **not rendered** | Run failed: no 'Oct' |
| pinned-month-categories | dark | — | **not rendered** | Run failed: no 'Oct' |
| report-spending-drill | light | — | **not rendered** | Run failed: 'Groceries' never came on screen |
| sms-editor-subcategory-picker | light | — | **not rendered** | Run failed: no 'Review' |
| sms-editor-subcategory-picker | dark | — | **not rendered** | Run failed: no 'Review' |
| sms-review-editor | light | — | **not rendered** | Run failed: no 'Review' |
| sms-review-rows | light | — | **not rendered** | Run failed: no 'Review' |
| sms-row-subcategory-chips | light | — | **not rendered** | Run failed: no 'Review' |
| sms-row-subcategory-chips | dark | — | **not rendered** | Run failed: no 'Review' |
