# Visual review fixes: Android

Requests 35 and 36. These are the fixes for the Android findings of
[reviews/area6-visual.md](../reviews/area6-visual.md), the visual review of the December release
(area 6). Text changes are listed in [inventory/visual-fixes-android.md](../inventory/visual-fixes-android.md).

No emulator and no Fold was driven: the capture agent was using `urbudget_phone`. Each check is one
of these:
- a unit test;
- the build;
- the review's own captures, looked at again;
- for layouts, the measurements worked out from the code.

## Branch and commits

- Branch `worktree-agent-afadd05ffe0ee84e6`, from `lead/merge` at `e81b3c38`.
- Commits, in order:

  | Commit | Findings |
  |---|---|
  | `a3086a24` | A6-F4, A6-F5, A6-F7, A6-F9, A6-F10, A6-F11, A6-F101 |
  | `2d0b6d62` | A6-F13, A6-F14, A6-F15 |
  | `f76dc8a8` | A6-F17, A6-F53, A6-F67, A6-F69, A6-F70, A6-F71, A6-F72 |
  | `146500a2` | A6-F19, A6-F20, A6-F21, A6-F77 |
  | `860d7e7e` | A6-F36, A6-F39, A6-F41, A6-F44, A6-F45, A6-F47, A6-F49, A6-F73, A6-F91, A6-F99, A6-F100 |
  | `b8d5f74b` | Merge of `lead/merge` at `c6abe0d5` (the loan figure fixes, A6-F8 and A6-F74) |
  | `c565f3ee` | A6-F12 (not listed for Android; done to match the desktop), A6-F51 |
  | `e138090a` | A6-F18, A6-F35, A6-F57, A6-F60, A6-F66, A6-F68 (part), A6-F76, A6-F96, A6-F98, and A6-F101's arrow in `Figure` |
  | `b97dd3ac` | Merge of `lead/merge` at `b27c8cb8` (desktop fixes; no Android file) |
  | this report's commit | the inventory and this report |

- Both merges were clean. In the first one, the lead's changes went into files this branch had also
  changed: `LoanHeader.kt`, `BudgetSheets.kt`'s `LinkedTargetRows`, `LoanPayoff.kt`, `LoanPlanner.kt`
  and `strings.xml`. Both sides are kept:
  - the header's "Includes … of estimated interest and fees" line sits beside this branch's
    "… of … set aside" sentence and its late line in the warning colour;
  - the linked target's reordered rows open this branch's single Edit plan.
- Nothing was pushed.

## Checks

```
cd android && JAVA_HOME=/opt/homebrew/opt/openjdk@21 ANDROID_HOME=$HOME/Library/Android/sdk \
  NDK_HOME=$HOME/Library/Android/sdk/ndk/30.0.16248370 CARGO_INCREMENTAL=0 \
  bash gradlew :app:testDebugUnitTest :app:lintDebug :app:compileDebugAndroidTestKotlin \
  --offline -PandroidAbis=arm64-v8a
```

Run at `b97dd3ac`, after both merges:

- **Unit tests:** 760 run, 1 failed. The failure is `StringResourcesTest.everyStringIsTranslated`,
  as expected: this branch's new keys are untranslated, along with the loan-figure fixes'.
- **Lint:** 460 errors, all `MissingTranslation`. There are 876 warnings against the 869 in the brief:
  - **+3** are `UnusedResources` for the keys this branch retired: `target_open_planner_for`,
    `category_delete_ready_to_assign` and `payoff_loan_details_payoff`. All three are listed for
    Gemini in the inventory. `payoff_funding` is retired too, but a test still reads it, so lint
    doesn't count it.
  - **The other 4** are not on any line written since `4f3c894f`, by this branch or a merge
    (checked against `git blame` for every warning with a line). Pinning them down would need a lint
    run at the base, which was not done.
- **androidTest:** `compileDebugAndroidTestKotlin` passes.

New unit tests:

| Test | Finding |
|---|---|
| `AmountPrivacyTest.anArrowBetweenMasksIsLifted` | A6-F101 |
| `EditReviewTest.anAccountsLoanPlansAndSchedulesReadAsSentences` | A6-F13 |
| `EditReviewTest.aListUsesTheLanguagesSeparator` | A6-F14 |
| `MoneyTest.anAmountKeepsItsCodeOnItsLine` | A6-F15 |
| `MoneyTest.aDateWithAnArabicMonthReadsInItsOwnDirection` | A6-F21 |
| `PayeeIndexTest.aRecentLineNamesItsSubcategory` | A6-F71 |
| `LoanPayoffTest.aLoansLateInstallmentsAreListed`, plus the funding expectation updated | A6-F44, A6-F41 |
| `CategoryStatusTest.anOverdueLinkedTargetIsPastDue` | A6-F12 |
| `ReportMathTest.aScheduledTransferIsNamedAsTheRegisterNamesIt` | A6-F51 |

The no-break space now joins an amount to its code (A6-F15). Five tests that compared amounts as
text had their expectations updated for it: four in `MoneyTest` and `BankReviewDefaultsTest`.

## Findings

These are every finding of the review whose platforms include Android, "all clients" among them.
A6-F8 and A6-F74 belong to the loan-figures agent and were not touched: no fix here changes which
"Owed" is shown. `reimburse-sheet-*` was not reviewed here.

**Counts**
- **41 fixed.** Seven of them were pre-existing or partly so: A6-F9, F10, F53, F57, F60, F66 and F67.
- **1 partly fixed, the rest pre-existing and left:** A6-F68.
- **0 not reproducible.**
- **2 skipped as instructed:** A6-F8 and A6-F74.
- **1 extra:** A6-F12 is not listed for Android. It was fixed to say the same as the desktop.

| Finding | Outcome | Commit | What changed |
|---|---|---|---|
| A6-F4 · Forecast planned loan row cut (phones) | Fixed | `a3086a24` | A Coming up row's title takes two lines, so "· planned loan payment" shows. A row that opens the plan has a chevron. |
| A6-F5 · Delete category before and after, large text | Fixed | `a3086a24` | A new `BesideOrUnder` keeps the label beside the figures while it fits in two lines without breaking a word. Otherwise the label takes the line and the figures go under it, whole. |
| A6-F7 · reconciled switch help cut | Fixed | `a3086a24` | The switch row shows every line of its help. |
| A6-F9 · Unassigned banner at the largest text (pre-existing) | Fixed | `a3086a24` | The figure is never cut. When "Unassigned ›" leaves it too little room, the name goes under it. |
| A6-F10 · spending ring and legend at 2.0 (pre-existing) | Fixed | `a3086a24` | The ring's middle grows only up to 1.3 times its size, because the hole doesn't grow, so its figure stays whole. In the legend, the share keeps its own column, and the figures go under the name when a word wouldn't fit. |
| A6-F11 · "Ready to Assign" | Fixed | `a3086a24` | The first row says Unassigned. |
| A6-F13 · "Loans: 3" | Fixed | `2d0b6d62` | A counted sentence (`review_impact_loans`). Tested. |
| A6-F14 · Latin comma in Arabic | Fixed | `2d0b6d62` | `Words.list` lists names the language's way. It uses Android's ICU list formatter on Android 13 and later; earlier versions join with the language's own separator. Tested. |
| A6-F15 · amount and code split | Fixed | `2d0b6d62` | `Money` joins a figure and its symbol or code with a no-break space, everywhere. The register's search still matches a typed ordinary space. Tested. |
| A6-F17 · the Category field cuts the subcategory | Fixed | `f76dc8a8` | The field takes two lines. At large text a split line's category takes the full line, and its amount field goes under it. |
| A6-F18 · picker column zig-zags | Fixed | `e138090a` | While any category can list its subcategories, every row keeps that button's room, so the pills and ticks line up. |
| A6-F19 · register chips unreadable | Fixed | `146500a2` | A row's chips flow onto another line instead of shrinking. Each category chip can be up to 150 dp wide, growing with the text size. The account name gives way first. |
| A6-F20 · filtered title cuts the child | Fixed | `146500a2` | The title is the subcategory, and its parent is the line under it. |
| A6-F21 · Arabic date range reversed | Fixed | `146500a2` | `Money.dated` isolates a date with an Arabic month in its own direction, and `Money.date` now uses it. Tested. |
| A6-F35 · long subcategory names | Fixed | `e138090a` | The subcategory manager shows the whole name. |
| A6-F36 · Compare debts opens empty | Fixed | `860d7e7e` | With the field empty, it compares at the minimums together and says so (`payoff_compare_minimums`). If the engine answers "short", it asks again at the required total. |
| A6-F39 · two Edit plan controls | Fixed | `860d7e7e` | For a single loan, a linked target's Edit plan, and its plan row, open the loan's plan, just as the loan's own Edit plan row does. With several loans, the target page lists each loan's plan as a row. |
| A6-F41 · Next: figures don't add up | Fixed | `860d7e7e` | "$170.00 of $250.00 set aside · $80.00 still needed". The whole is the month's payment, so the parts add up to it. The figures are still the engine's, unchanged. Tested. |
| A6-F44 · orange line with no reason, late installment missing | Fixed | `860d7e7e` | The planner reads the reservations' `arrears` and lists late installments first, in the warning colour. A coming installment is coloured only when it's short. Tested. |
| A6-F45 · Pay's Late: line | Fixed | `860d7e7e` | The line is in the warning colour when the installment is overdue. |
| A6-F47 · Remove plan pattern | Fixed | `860d7e7e` | The button is red, and it asks first in a dialog whose confirm button is red. The removal can be undone from the toast, as before. |
| A6-F49 · two answers side by side | Fixed | `860d7e7e` | The answers sit one under the other. |
| A6-F51 · one payment, three names | Fixed | `c565f3ee` | In Coming up and in Due now, a scheduled transfer with no payee is named as the register names it: "Transfer: Auto Loan". The name comes from the schedule's two accounts, because the engine names the other side only when it's on budget. Tested. |
| A6-F53 · rows break inside words (mostly pre-existing) | Fixed | `f76dc8a8` | Fixed in three places, each flagged by the review:<br>• **Split amount field:** no longer a fixed 124 dp at large text.<br>• **Register header buttons:** side by side only while each fits (`EvenOrStacked`).<br>• **Reimbursement lines:** they stack (`ListRow` `stackable`). |
| A6-F57 · notices at accessibility sizes (pre-existing component) | Fixed | `e138090a` | From font scale 1.5, a notice's action goes under its sentence. This was a small change to the shared `Notice`. |
| A6-F60 · delete message mentions transfers (pre-existing) | Fixed | `e138090a` | A transaction with no transfer gets "You can undo the change." (`transaction_delete_message_plain`). |
| A6-F66 · month switcher at 2.0 (pre-existing) | Fixed | `e138090a` | The month grows with the text size only up to 1.3×, the "large text" setting, where the review's captures show it fits. The bar's buttons don't grow, so its arrows no longer run under them. |
| A6-F67 · account names break mid-word | Fixed | `f76dc8a8` | At the largest text, the balance goes under the name (`ListRow` `stackable`). |
| A6-F68 · other cuts at 2.0 (pre-existing) | Part fixed, part left | `e138090a` | **Fixed:** the report drill's three figures go one under another when one doesn't fit, so "Transactio" is gone.<br>**Left, each in a shared component used by every page or sheet, so not a small fix:**<br>• **Bottom tab labels:** the system navigation bar's labels.<br>• **Sheet titles and the "?" running into Save:** `SheetHeader` keeps a fixed 96 dp clear on each side, but at 2.0 Cancel and Save are wider than that. A fix needs a header layout that measures both ends, and that changes every sheet.<br>• **The top bar's clipped subtitle:** `PhoneTopBar` is a fixed 64 dp tall, and the pages' glass room is laid out against that height.<br>• **The budget rows' "Credit / Card …" and "needed this mo…" at 1.3:** they predate December. |
| A6-F69 · "Split" for a one-category split | Fixed | `f76dc8a8` | It names the category the lines share. |
| A6-F70 · Due within doesn't look changeable | Fixed | `f76dc8a8` | It has a chevron, like the Learn reminder rows. |
| A6-F71 · payee's recent transactions show the parent | Fixed | `f76dc8a8` | It names the subcategory's path. Tested. |
| A6-F72 · "Loan details & payoff" opens the planner | Fixed | `f76dc8a8` | The item says "Payoff planner", with the planner's symbol. |
| A6-F73 · Needs a look pushes the actions off screen | Fixed | `860d7e7e` | Needs a look now comes after the header's buttons. |
| A6-F76 · Quick assign has no eye | Fixed | `e138090a` | While amounts are hidden, the preview's figure box has its own eye, using the reconciled review's pattern. Revealed, its figures, rows and warning show exactly; masked again, they hide, and closing the sheet ends it. The toast after Apply still follows the setting. |
| A6-F77 · Scheduled band as bare masks | Fixed | `146500a2` | "30 days: ••• in  ••• out" (`scheduled_band_in`/`_out`). |
| A6-F91 · plan row uses the target symbol | Fixed | `860d7e7e` | The plan's own symbol (event-repeat). |
| A6-F96 · rows with no icon under rows with icons | Fixed | `e138090a` | The reminder's switch, day and time rows have symbols, in the icon column of the check-in row. |
| A6-F98 · total row looks like its children | Fixed | `e138090a` | The total is bold (`ListRow` `total`). |
| A6-F99 · Compare debts wording | Fixed | `860d7e7e` | "Each month for all of them (USD)" and "Owed $4,200.00 · …". The English changed; see the inventory. |
| A6-F100 · Needs a look actions indented | Fixed | `860d7e7e` | The actions sit flush with their sentence. |
| A6-F101 · arrow sits below the masks | Fixed | `a3086a24`, `e138090a` | `maskArrows` lifts "→"/"←" between masks. It is used by Delete category and, through `Figure`, by Quick assign. Tested. |
| A6-F12 · overdue loan target (desktop, iPhone, iPad) | Fixed, to match the desktop | `c565f3ee` | Android said the same "needed by November 28th" for a date gone by. It now says "… needed, past due since November 28th". Tested. |
| A6-F8, A6-F74 | Skipped | — | The loan-figures agent's. Merged from `lead/merge` in `b8d5f74b`. |

Not an A6 finding, so not done: an eye on the delete preview (capture item 14). Android's Delete
category has no eye of its own; it would follow A6-F76's pattern.

## Captures to re-take (Android)

Scene names are from `visual/captures.md`. "all" means every condition the scene has there.

The loan scenes also change with the merged A6-F8 and A6-F74 fixes, so they need re-taking at this
branch's head in any case.

| Scene | Conditions | For |
|---|---|---|
| forecast-planned-loan-row, report-forecast | light | A6-F4, A6-F51 |
| forecast-due-now | light | A6-F51 |
| category-delete-replacement | all | A6-F5 (large text, large text 2.0), A6-F11, A6-F101 (amounts hidden) |
| category-delete | light | A6-F11 |
| account-protection-switch | all | A6-F7 |
| budget-overview | large text 2.0, large text, Arabic | A6-F9, A6-F57, A6-F66; A6-F15 (Arabic) |
| budget-actions-menu, subcategory-manager | large text 2.0 | A6-F9 (the banner behind) |
| quick-assign-limit | all | A6-F9 (large text 2.0), A6-F76 (amounts hidden: once as it opens, once after tapping its eye), A6-F101 |
| report-subcategory-rows | large text 2.0, large text | A6-F10, A6-F68 (the drill's figures) |
| pinned-month-categories | large text 2.0 | A6-F10 |
| account-impact-confirm | all | A6-F13, A6-F14 (Arabic) |
| editor-child | large text 2.0, large text | A6-F17 |
| editor-split-children | large text 2.0, large text | A6-F17, A6-F53 |
| category-picker-children | all | A6-F18 |
| register-paths | all | A6-F19, A6-F53 (large text 2.0), A6-F77 (amounts hidden) |
| register-child-filter | all | A6-F19, A6-F20, A6-F21 (Arabic) |
| saved-views | large text 2.0, large text | A6-F19, A6-F53 |
| subcategory-manager | all | A6-F35 |
| loan-compare | all | A6-F36, A6-F99 |
| linked-target | light | A6-F12, A6-F39 |
| category-sheet-loan, loan-category-section | light | A6-F39, A6-F91 |
| shared-loan-category | light | A6-F12, A6-F39, A6-F41 |
| loan-header, loan-issues | light | A6-F41, A6-F49, A6-F73, A6-F100 |
| loan-planner-planned | all | A6-F44 |
| loan-payment-planned | light | A6-F45 |
| loan-plan-form | all | A6-F47 (also with Remove plan tapped, for the dialog) |
| payee-rules-apply | large text 2.0 | A6-F57 |
| confirm-delete-transaction | light | A6-F60 (a purchase); a transfer keeps the old message |
| accounts-list-rules, account-menu | large text 2.0 | A6-F67 |
| reimburse-by-child | all | A6-F53 (large text 2.0), A6-F69 |
| widget-settings-due-within | all | A6-F70 |
| payee-default-pair | all | A6-F71 |
| balance-sheet-loan-row | light | A6-F72 |
| learn-checkin-reminder | light | A6-F96 |
| activity-by-child | all | A6-F98 |
