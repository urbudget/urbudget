# Visual review fixes: the desktop

Requests 35 and 36. Fixes for the desktop findings of
[reviews/area6-visual.md](../reviews/area6-visual.md) (area 6, the visual review of the December
release). Text changes are in [inventory/visual-fixes-desktop.md](../inventory/visual-fixes-desktop.md).
Only synthetic data was used. The desktop app and a browser were not driven: every check is a test,
the type check, or the review's own captures looked at again.

## Branch and commits

- Branch `worktree-agent-a5d37f3d8d855b57e`, from `lead/merge` at `4f3c894f`.
- Commits, in order:

  | Commit | Findings |
  |---|---|
  | `b91bbe74` | A6-F1 |
  | `89606f72` | A6-F2 |
  | `a284d191` | A6-F3 |
  | `fc4c319c` | A6-F4, A6-F51 |
  | `fb1ae651` | A6-F11, A6-F32, A6-F33, A6-F34 |
  | `97d71d37` | A6-F13, A6-F14, A6-F29, A6-F30 |
  | `47343796` | A6-F15 |
  | `4eda2420` | A6-F12 |
  | `980a7218` | A6-F38 |
  | `c6b4b7f9` | A6-F16, A6-F17, A6-F18 |
  | `f3724021` | A6-F22, A6-F23, A6-F24, A6-F58, A6-F64, A6-F71, A6-F83 |
  | `40dc2fe7` | A6-F25, A6-F63 |
  | `bc7c4a9f` | A6-F27, A6-F28, A6-F78 |
  | `56dcb467` | A6-F35, A6-F80, A6-F81 |
  | `678c32ed` | A6-F82 |
  | `dd83c51f` | A6-F36, A6-F37, A6-F39, A6-F40, A6-F41, A6-F42, A6-F43, A6-F44, A6-F45, A6-F47, A6-F84, A6-F85, A6-F86, A6-F87 |
  | `a9f0ba18` | A6-F46 |
  | `9496cf57` | A6-F79 |
  | `f7a2b3c3` | Merge of `lead/merge` at `c6abe0d5` (the loan figure fixes, A6-F8 and A6-F74) |
  | this report's commit | the inventory and this report |

- The merge had one conflict, the import line of `LoanPlanner.tsx`: this branch added `arrearsText`,
  `lead/merge` added `owedIncludesText`. Both are kept. Everything else merged on its own; the loan
  header keeps the lead's "Includes … of estimated interest and fees" line and this branch's
  funding sentence, answer groups and end-column buttons.
- Nothing was pushed.

## Checks

`cd desktop && npx tsc --noEmit -p tsconfig.json && npx vitest run --testTimeout=60000`, after the merge:

- Type check: passes.
- Tests: 1,437 passed, 26 failed, of 1,463 in 127 files. The 26 are all `src/i18n/catalog.test.ts`,
  as expected: for each of the 13 languages, the strings untranslated (this branch's new keys among
  them) and the plural-forms check.

## Findings

Desktop findings of the review, every one whose platforms include the desktop. A6-F8 and A6-F74
belong to the loan-figures agent and were not touched: no fix here changes which "Owed" is shown.
`reimburse-sheet-*` was not reviewed here.

Counts: **51 fixed** (3 of them pre-existing: A6-F63, A6-F64, A6-F82), **1 pre-existing and left**
(A6-F65), **0 not reproducible**, 2 skipped as instructed (A6-F8, A6-F74).

| Finding | Outcome | Commit | What changed |
|---|---|---|---|
| A6-F1 · major · Arabic paths read child-first | Fixed | `b91bbe74` | `subcategoryPath` starts with a right-to-left mark in a right-to-left language, so a `plaintext` cell lays the path out parent first. Every place that draws a path uses it (picker, field, register, chips, payees, reports, activity); the picker's search strips the mark. A refund note's " › child" inside its sentence is left as it is: the sentence's own direction lays it out. Test in `subcategoryEditors.test.tsx`. |
| A6-F2 · major · activity popover overlap | Fixed (CSS) | `89606f72` | The subcategory rows and the head and foot keep their size; only the transaction list shrinks and scrolls. |
| A6-F3 · major · statement note never shows | Fixed | `a284d191` | The payee cell's name, bank text and memo sit in one cut line; the statement note and the refund note are lines of their own under it, the statement's in the secondary colour. Test in `BankImport.test.tsx`. |
| A6-F4 · major · Forecast planned loan row cut | Fixed | `fc4c319c` | The Forecast's Payee column takes the table's spare width (`useReportColumns` `grow`), so "planned loan payment", Open plan and the due warning show at default widths. Test in `reports/Forecast.test.tsx`. |
| A6-F11 · Delete category says Ready to Assign | Fixed | `fb1ae651` | The first row says Unassigned. Tests in `CategoryReplacement.test.tsx` and `privacySweep.budget.test.tsx`. |
| A6-F12 · overdue target worded as a deadline ahead | Fixed | `4eda2420` | An overdue linked loan target whose due date has passed says "… needed, past due since …". Test in `TargetDeadlines.test.tsx`. |
| A6-F13 · "Loans: 3" | Fixed | `97d71d37` | A counted sentence through `tn`. Test in `EditReview.test.tsx`. |
| A6-F14 · Latin ", " in Arabic | Fixed | `97d71d37` | The impact lists join names with the language's list (`list`). Test (Arabic) in `EditReview.test.tsx`. |
| A6-F15 · amount and code split | Fixed on the flagged surface | `47343796` | Quick assign's Assigned column keeps each amount whole with its code and breaks after the arrow. `money()` itself still joins with an ordinary space: 28 test files compare its output, and the review cites only this column on the desktop. |
| A6-F16 · Arabic chevron points right | Fixed | `c6b4b7f9` | One chevron-right icon in either direction; the stylesheet mirrors it. Test in `subcategoryEditors.test.tsx`. |
| A6-F17 · the field cuts the subcategory | Fixed | `c6b4b7f9` | The field ends a cut choice in "…" and its tooltip is the whole path. Test in `subcategoryEditors.test.tsx`. |
| A6-F18 · picker column zig-zags | Fixed | `c6b4b7f9` | While browsing a list that has categories to open, every row keeps the open button's room, so amounts line up; a row with the button is highlighted whole. Test in `subcategoryEditors.test.tsx`. |
| A6-F22 · rule editor grid not widened | Fixed (CSS) | `f3724021` | Four fields and the buttons in one row when the subcategory shows. |
| A6-F23 · "Rule subcategory" label | Fixed | `f3724021` | Visible label "Subcategory"; accessible name still "Rule subcategory". Test in `PayeesPage.test.tsx`. |
| A6-F24 · stale default shows "No subcategory" | Fixed | `f3724021` | The stale subcategory shows as chosen (disabled) with its note; No subcategory then saves the change. Test in `PayeesPage.test.tsx`. |
| A6-F25 · waiting reason only in the closed dropdown | Fixed | `40dc2fe7` | A row waiting for a choice has its field in the warning colour, and the reason is its tooltip. Test in `BankImport.test.tsx`. |
| A6-F27 · help promises an eye | Fixed | `bc7c4a9f` | The help says how the desktop shows a hidden amount. Text only. |
| A6-F28 · prompt focuses Export | Fixed | `bc7c4a9f` | Cancel has focus. Test in `privacy.test.tsx`. |
| A6-F29 · two messages for one decline | Fixed | `97d71d37` | A declined review (`ReviewDeclined`) gives no error text, and the toast ignores an empty message. Test in `EditReview.test.tsx`. |
| A6-F30 · account name styled as a heading | Fixed (CSS) | `97d71d37` | The review table's row headers read as cells. |
| A6-F32 · Delete category table | Fixed | `fb1ae651` | Rows are `data-table` cells in a rounded box. Test (row headers) in `CategoryReplacement.test.tsx`. |
| A6-F33 · default fieldset | Fixed (CSS) | `fb1ae651` | Keep as subcategory and the loans' choice are boxed panels with styled legends. |
| A6-F34 · focus on × | Fixed | `fb1ae651` | The picker takes focus. Test in `CategoryReplacement.test.tsx` (fails without the fix). |
| A6-F35 · long subcategory names cut | Fixed (CSS) | `56dcb467` | The inspector's names wrap in full, as on the iPhone. |
| A6-F36 · Compare debts opens empty | Fixed | `dd83c51f` | It reads the minimums' total, then compares at it until an amount is typed, and says so; it never shows "Enter at least that" for the empty field. Test in `LoanPlan.test.tsx`. Desktop only: the phones and the engine are other agents'. |
| A6-F37 · debt names look like headings | Fixed (class) | `dd83c51f` | The table has `loan-compare`, as the planner's. Checked in the same test. |
| A6-F38 · `.notice.warning` blue, sentence repeated | Fixed | `980a7218` | `.notice.warning` takes the warning colours; the inspector's repeated sentence is gone. |
| A6-F39 · two Edit plan controls | Fixed | `dd83c51f` | A linked target has no Edit plan of its own when each loan it's linked to has its card (with Edit plan) above it. Test in `effectiveTarget.test.tsx`. |
| A6-F40 · buttons mid-header | Fixed (CSS) | `dd83c51f` | The header's actions always take its end column. |
| A6-F41 · Next: figures don't add up | Fixed | `dd83c51f` | When set aside and still needed are of the month's whole transfer, not the installment named, the sentence names that amount. The figures are the engine's, unchanged. Test in `LoanHeader.test.tsx`. |
| A6-F42 · "due on the 5" | Fixed | `dd83c51f` | `ordinal()` in English. Test in `LoanPlan.test.tsx`. |
| A6-F43 · "on the 12/05/2026" | Fixed | `dd83c51f` | "The {amount} transfer on {date}". Text only. |
| A6-F44 · orange line with no reason, late installment missing | Fixed | `dd83c51f` | The list reads the reservations' arrears (it read only `items`) and lists what's late first, in the warning colour; a later line is coloured only when it's short. Test in `LoanPlan.test.tsx`. |
| A6-F45 · Pay's Late: line | Fixed | `dd83c51f` | Warning colour when overdue, room before Amount. Test in `LoanHeader.test.tsx`. |
| A6-F46 · More options squeezed | Fixed (CSS, tooltip) | `a9f0ba18` | The footer's height is fixed (the register's row heights count on it), so its buttons keep one line and an error takes the rest, two lines at most, the whole in its tooltip. |
| A6-F47 · Remove plan solid red | Fixed (class) | `dd83c51f` | `secondary danger-text`, as Delete account. |
| A6-F51 · one payment, three names | Fixed | `fc4c319c` | The Forecast names a scheduled transfer "To: account" / "From: account", as the register does. Test in `reports/Forecast.test.tsx`. |
| A6-F58 · Apply banner | Fixed (class) | `f3724021` | The app's `.notice`. |
| A6-F63 · Importing into wraps (pre-existing) | Fixed (CSS, tooltip) | `40dc2fe7` | Small: the item keeps one line with "…" and the whole text as its tooltip. |
| A6-F64 · Delete off screen at 125% (pre-existing) | Fixed (CSS) | `f3724021` | Small: Edit and Delete stick to the table's end when it scrolls sideways. |
| A6-F65 · dark filled buttons 2.5–3:1 (pre-existing) | Left | — | Every primary and danger button in dark mode, app-wide, and not on a December surface: raising it means new dark `--accent`/`--negative` fills or dark text on them, a design choice for the owner that changes every dark capture. |
| A6-F71 · payee's recent transactions show the parent | Fixed | `f3724021` | The path, as the register names the line. Test in `PayeesPage.test.tsx`. |
| A6-F78 · no divider between privacy rows | Fixed (markup) | `bc7c4a9f` | The rows are a `setting-list`. |
| A6-F79 · balance mode under Credit limit | Fixed | `9496cf57` | Money owed / Positive balance follows the opening balance; Credit limit comes after. Test in `accounts.test.tsx`. |
| A6-F80 · Subcategories heading | Fixed (CSS) | `56dcb467` | Joins the inspector's shared heading rule. |
| A6-F81 · bare Save | Fixed (class) | `56dcb467` | `primary`. |
| A6-F82 · Delete… centred (pre-existing) | Fixed (CSS) | `678c32ed` | Small: a danger menu item is at the start, at the menu's weight. |
| A6-F83 · default pair different widths | Fixed (CSS) | `f3724021` | The subcategory ends where the category's field does, before its Clear. |
| A6-F84 · answers wrap alone | Fixed (markup, CSS) | `dd83c51f` | Each issue's answers are one group that wraps as a unit. |
| A6-F85 · planner spacing | Fixed (CSS) | `dd83c51f` | Room under What if and above the footnote. |
| A6-F86 · default legend | Fixed (CSS) | `dd83c51f` | A legended group in Review payment lines is boxed as Loan details. |
| A6-F87 · Interest touches its chevron | Fixed (CSS) | `dd83c51f` | The select keeps its width; the amount beside it gives way. |

Fixes with no test of their own, because they are CSS, a class or text only: A6-F2, F15, F22, F27,
F30, F33, F35, F37 (checked in the F36 test), F38, F40, F43, F46, F47, F58, F63, F64, F78, F80, F81,
F82, F83, F84, F85, F86, F87.

Large text: the desktop's `-large` captures are CSS zoom and, as the review says, not
representative; no desktop finding is large-text only. The fixes for A6-F17, F25, F35, F46, F63 and
F64 are the ones that matter most at larger text (cut text ends in "…" with a tooltip, or wraps).

## Captures to re-take (desktop)

Scene names from `visual/captures.md`. "all" is each condition the scene has there.

| Scene | Conditions | For |
|---|---|---|
| register-paths | Arabic | A6-F1 |
| register-child-filter | Arabic | A6-F1 |
| editor-child | all | A6-F1 (Arabic), A6-F17 |
| editor-split-children | all | A6-F1 (Arabic), A6-F17 |
| transaction-inline-editor | all | A6-F17 |
| category-picker-children | all | A6-F1 (Arabic), A6-F16 (Arabic), A6-F18 |
| category-picker | light | A6-F18 |
| bulk-categorize-children, report-subcategory-rows, reimburse-by-child | Arabic | A6-F1 |
| activity-by-child | all | A6-F1 (Arabic), A6-F2 |
| bank-review-statement-note | light | A6-F3 |
| bank-review-suggestion | all | A6-F25, A6-F63 |
| forecast-due-now, forecast-planned-loan-row, report-forecast | light | A6-F4, A6-F51, A6-F38 |
| category-delete, category-delete-keep, category-delete-replacement | all | A6-F11, A6-F32, A6-F33, A6-F34 |
| account-impact-confirm | all | A6-F13, A6-F14 |
| review-declined | light | A6-F29 |
| edit-review-reconciled | all | A6-F30 |
| quick-assign-limit | all | A6-F15 |
| budget-overview | wide | A6-F12 |
| shared-loan-category | light | A6-F12, A6-F38, A6-F39, A6-F41 |
| loan-category-section, category-inspector | light | A6-F39 |
| payee-rule-child | all | A6-F22, A6-F23, A6-F58 |
| payee-rule-editor | light | A6-F22 |
| payee-needs-updating, payee-default-pair | all | A6-F24, A6-F71, A6-F83 |
| payee-rules-apply | all | A6-F58, A6-F64 |
| payees-rules, payees-page | light | A6-F58, A6-F71 |
| settings-privacy | all | A6-F27, A6-F78 |
| settings-general-privacy | light | A6-F27, A6-F78 |
| real-amounts-prompt | amounts hidden | A6-F28 |
| subcategory-manager | all | A6-F35, A6-F80 |
| subcategory-archived | all | A6-F35, A6-F80 |
| target-forecast-treatment | all | A6-F80 |
| category-context-menu, register-row-context-menu, sidebar-account-menu | light | A6-F82 |
| loan-compare | all | A6-F36, A6-F37 |
| loan-header | all | A6-F40, A6-F41, A6-F84 |
| loan-student-register, loan-register-header | light | A6-F40, A6-F41 |
| loan-planner, loan-planner-planned | light | A6-F42, A6-F44, A6-F85 |
| loan-plan-form | light | A6-F43, A6-F47 |
| loan-payment, loan-payment-planned | light | A6-F45, A6-F87 |
| loan-reshape | light | A6-F86 |
| loan-matched-amount-refused | light | A6-F46, A6-F84 |
| account-balance-mode | all | A6-F79 |

The loan scenes change with the merged A6-F8 and A6-F74 fixes too, so they need re-taking at this
branch's head in any case.
