# Visual fixes, iPhone and iPad: review 6

Requests 35 and 36. Fixes for the iPhone and iPad findings of
[reviews/area6-visual.md](../reviews/area6-visual.md), in the SwiftUI client (`ios/`). Text changes are in
[inventory/visual-fixes-ios.md](../inventory/visual-fixes-ios.md). Only synthetic data was used. No screen was
captured: the scenes to re-take are listed at the end.

## Branch and commits

- Branch `worktree-agent-a7d7d04ea3d27e9ee`, worktree `.claude/worktrees/agent-a7d7d04ea3d27e9ee`, from `lead/merge`
  at `4f3c894f`.
- Commits, in order:
  - `57756178` Paths and amounts read right in Arabic and never break (A6-F1, A6-F15, A6-F59, A6-F71; the list and
    change helpers A6-F14 and A6-F95 use).
  - `dea413a2` The close-account question and the edit review (A6-F6, A6-F13, A6-F14, A6-F31, A6-F93).
  - `08a53b68` Hidden amounts keep their fields, an eye and their labels (A6-F75, A6-F76, A6-F77, A6-F95).
  - `b2d43558` Loans and Forecast (A6-F4, A6-F12, A6-F36, A6-F39, A6-F43, A6-F45, A6-F49, A6-F50, A6-F51, A6-F89,
    A6-F90, A6-F91).
  - `e4ae8382` Large text (A6-F5, A6-F9, A6-F17, A6-F18, A6-F19, A6-F48, A6-F53, A6-F54, A6-F55, A6-F57, A6-F62,
    A6-F88, A6-F97).
  - `ec7341e4` Smaller fixes (A6-F11, A6-F26, A6-F56, A6-F58, A6-F60, A6-F61, A6-F92, A6-F94, A6-F96).
  - `06a2334a` The 12 new catalog keys, the inventory and `VisualReviewFixesTests`.
  - `76376171` Merge of `lead/merge` at `b27c8cb8` (it carries `c6abe0d5`, the loan figure fixes A6-F8 and A6-F74,
    and the desktop visual fixes). One conflict, `Localizable.xcstrings`: both sides only added keys before the last
    entry (4 there, 12 here). Resolved key by key: the base's entries, then lead/merge's block, then this branch's,
    then the last entry, written with `json.dumps(indent=2, ensure_ascii=False, separators=(',', ': '))` and a
    newline. Against either parent the file only gains lines (12 and 55). `LoanPlannerView.swift`,
    `LoanPayoffViews.swift`, `TransactionsList.swift`, `CategorySheet.swift` and `CategoryStatus.swift` merged on
    their own.
  - This report, in the commit after them.
- Nothing was pushed.

## Outcomes

47 fixed, 1 not reproduced here (A6-F52), 0 pre-existing and left. A6-F8 and A6-F74 are the loan agent's (merged in
`76376171`); `reimburse-sheet-*` was skipped as asked.

| Finding | Outcome | Commit | What changed |
| --- | --- | --- | --- |
| A6-F1 · Arabic paths drawn left to right (major) | Fixed | `57756178` | `subcategoryPath` starts with U+200F (right-to-left mark) when the app's language, or a widget's, is right to left, so the paragraph runs right to left and the parent is drawn on the right; each name stays isolated. Every path now goes through it: register rows and split chips, the transaction and schedule editors, the picker, saved views, the filtered register, payee defaults and rules (`planningPairName`, which built "parent › child" itself), the bank review's refund name and the widgets. Core Text test: the parent is drawn right of the child, for Arabic and Latin names. |
| A6-F4 · planned loan row cut on the phone | Fixed | `b2d43558` | Coming up's and Due now's titles take two lines; a row that opens its plan shows the chevron that says so. |
| A6-F5 · Delete category amounts break at large text (major) | Fixed | `e4ae8382` | `DeleteFigureRow`: label and figures side by side while they fit (the label keeps 108 pt, scaled), else figures under the label, else before over "→ after". Each amount stays on one line (`lineLimit(1)`, scales to 70%). |
| A6-F6 · iPad Close account popover clips its action (major) | Fixed | `dea413a2` | The question names three scheduled transactions and counts the rest ("Rent, Salary, Insurance and 2 more"), so the message no longer fills the popover. |
| A6-F8 · two Owed figures | The loan agent's | (`c6abe0d5`) | Left alone, as asked; arrived in the merge. |
| A6-F9 · Unassigned banner, largest text | Fixed | `e4ae8382` | At accessibility sizes the banner stacks: the figure, then "Unassigned" with the chevron, then its note. |
| A6-F11 · "Ready to Assign" in the delete table | Fixed | `ec7341e4` | The row says Unassigned, the existing key. |
| A6-F12 · overdue loan target worded as a deadline | Fixed | `b2d43558` | A linked loan target whose date has passed reads "$230.00 more needed, overdue since November 28th" (new keys). |
| A6-F13 · "Loans: 3" | Fixed | `dea413a2` | "%lld loan payoff plans use this account." with English plural forms, from `impact.loans`; the generic line no longer takes that key. |
| A6-F14 · Latin ", " in Arabic lists | Fixed | `57756178`, `dea413a2` | `AppLanguage.list`: `ListFormatStyle` in the app's language, each name isolated in Arabic. |
| A6-F15 · "107.06 / SAR" | Fixed | `57756178` | `CurrencyText` joins an amount and its code or symbol, and groups thousands, with U+00A0 (no-break space). `Money.parse` reads both back; the conversation export writes plain spaces (`CurrencyText.plain`). |
| A6-F17 · the Category field cuts the subcategory | Fixed | `e4ae8382` | The transaction form's Category row takes two lines. |
| A6-F18 · picker pills zig-zag; "Gro- / ceries" | Fixed | `e4ae8382` | When any row can open its subcategories, every row (Unassigned and Uncategorized too) keeps the 44 pt chevron slot; at accessibility sizes the pill goes under the name. |
| A6-F19 · register split chips unreadable | Fixed | `e4ae8382` | Chips are measured in full with the account name taking only what's left (it gives way first); when they don't fit, one chip a line, then the account and Approve. A chip wider than the row ends in "…" after its path's start. |
| A6-F26 · bank review schedule option cut | Fixed | `ec7341e4` | "Add as the scheduled transaction", with "Rent · due 5 Jan 2027" as the menu item's subtitle and under the chosen choice; VoiceOver reads both. Test updated. |
| A6-F31 · edit review sheets not in the accent | Fixed | `dea413a2` | The hosted sheet gets `.tint(.urAccent)`, as the app's root and the sync screen do. |
| A6-F36 · Compare debts opens with nothing compared | Fixed | `b2d43558` | With the field empty and the engine answering "short", the comparison is asked again at the minimums together (the prompt's figure), and the footer says "Compared at the minimums together, … Enter more to see what paying extra does." |
| A6-F39 · two "Edit plan" controls | Fixed | `b2d43558` | When the target is one loan's plan, the target row's Edit plan opens that plan's form, and that loan's card leaves out its own. With several linked loans the row still opens the page listing them. |
| A6-F43 · "on the 12/05/2026" | Fixed | `b2d43558` | "The %@ transfer on %@" (new key; the old one had English only). |
| A6-F45 · "Late:" not in the warning colour | Fixed | `b2d43558` | Pay's installment line is `urWarning` when overdue, as the loan card and register header are. |
| A6-F48 · loan labels cut | Fixed | `e4ae8382` | "Each month for all of them" and "Of which interest and fees" are `AmountField` rows, whose label wraps (the field keeps its prompt and hidden-amount mask). |
| A6-F49 · Needs a look answers side by side | Fixed | `b2d43558` | "Enter the transfer" and "Skip it…" are one a line, like the other answers. |
| A6-F50 · "Transfer: Auto Loan" inside the Auto Loan | Fixed | `b2d43558` | A payee-less scheduled transfer is "To: …"/"From: …" the account at its other end from the register's side. |
| A6-F51 · one payment, three names | Fixed | `b2d43558` | Coming up and Due now name it the same way, from the schedule's two accounts (`ReportBudget.scheduleEnds`), else the engine's peer; the category name is the last resort. |
| A6-F52 · iPad budget toolbar folds into "•••" | Not reproduced | — | The review couldn't confirm the cause and neither could the code: the toolbar is the same however the inspector opens, and both ways give the same width. Seeing it needs a capture, which this brief rules out. A candidate, untried: `visibilityPriority(.high)` on the trailing items (iOS 27, behind `#available`, as the app targets iOS 17). Re-take `target-forecast-treatment` and `subcategory-manager` on iPad. |
| A6-F53 · rows break inside words at large text | Fixed | `e4ae8382` | At accessibility sizes a scheduled row stacks the category, the date, then Enter and Skip; the Scheduled band puts its figures under its title. |
| A6-F54 · Uncategorized row off the grid | Fixed | `e4ae8382` | Laid out as `CategoryLine`: fixed Assigned and Available widths (two flexible frames shared the room evenly, hence the ~11 pt offset), and the same stacked layout at large text, with "Assigned" named. |
| A6-F55 · "Spend- / ing" | Fixed | `e4ae8382` | A name keeps 108 pt (scaled) beside its figure, else the figure goes under it. |
| A6-F56 · "this phone" on an iPad | Fixed | `ec7341e4` | On an iPad, "this device" (two new keys); the iPhone keeps its translated "this phone". |
| A6-F57 · notice action squeezes the text | Fixed | `e4ae8382` | At accessibility sizes every action goes under the text. |
| A6-F58 · rules Apply banner narrower than the cards | Fixed | `ec7341e4` | `listRowInsets(EdgeInsets())`, as the bank review's notices. |
| A6-F59 · "total - / $1,883.00" | Fixed | `57756178` | A word joiner (U+2060) keeps a minus with a symbol after it; amounts that start with a digit already held. |
| A6-F60 · Delete transaction talks about transfers | Fixed | `ec7341e4` | Only a transfer (or a split with a transfer line) mentions both sides; otherwise "You can undo the change." |
| A6-F61 · category sheet title cut | Fixed | `ec7341e4` | A name over 12 characters leads the page in full (as beside the budget on iPad) and the bar's title is left empty. |
| A6-F62 · chart readout cut | Fixed | `e4ae8382` | The readout's name wraps up to three lines; the figure keeps its line. |
| A6-F71 · payee recent transactions name the parent | Fixed | `57756178` | A one-line transaction is named by `lineName`, the register's path. Test added. |
| A6-F74 · shared loan breakdown doesn't add up | The loan agent's | (`c6abe0d5`) | Left alone; arrived in the merge. |
| A6-F75 · masked split field loses its border | Fixed | `08a53b68` | `privateAmount(bordered:)`: the field stays (its text in clear ink, never drawn), the mask sits over it at the border's inset. |
| A6-F76 · Quick assign review has no eye | Fixed | `08a53b68` | `AmountReveal` and `AmountRevealButton` in the figures' header while hidden, as the delete review's; every figure of the review goes through the eye; the toast after applying stays masked. |
| A6-F77 · "••• •••" in the Scheduled band | Fixed | `08a53b68` | "••• in" and "••• out" while hidden (new keys); shown amounts keep their signs. Test added. |
| A6-F88 · wrapped split path centred | Fixed | `e4ae8382` | Leading alignment in the transaction and schedule editors. |
| A6-F89 · menu value under its label | Fixed | `b2d43558` | Monthly transfer and Forecast treatment have their label above the menu. The payee forms at large text keep the platform's own wrapping. |
| A6-F90 · "Edit plan" repeated as a section header | Fixed | `b2d43558` | The section is "Payments". |
| A6-F91 · plan rows use the target symbol | Fixed | `b2d43558` | `chart.line.downtrend.xyaxis` for Edit plan and Set up payoff plan. |
| A6-F92 · "Suggested: same payee" gap and separator | Fixed | `ec7341e4` | A compact symbol-and-text line, and the separator starts at the row. |
| A6-F93 · Before and After laid out differently | Fixed | `dea413a2` | One layout for both: side by side while every value fits, else each under its label. |
| A6-F94 · empty footer before Credit limit | Fixed | `ec7341e4` | The footer is left out when it has nothing to say. |
| A6-F95 · "→" left to right in Arabic | Fixed | `57756178`, `08a53b68` | `AppLanguage.change` reads right to left in Arabic with "←", as the delete review's table. |
| A6-F96 · rows without an icon under rows with one | Fixed | `ec7341e4` | The payee forms' Subcategory row, its "Needs updating" line and the clear buttons are Labels in the icon column; the check-in reminder has a bell in it, and its Day and Time start at its words. |
| A6-F97 · "Average" indented when stacked | Fixed | `e4ae8382` | Stacked figures all start at the edge. |

## Hidden amounts

No figure is drawn while amounts are hidden that wasn't before. A6-F75's field draws its text in clear ink under the
mask (VoiceOver still reads "Amount hidden"); A6-F76's eye only reveals the review it sits in, for as long as
`AmountReveal` holds, and its toast is masked; A6-F77's labels carry only the mask. A6-F36's comparison at the
minimums reads `Money.format`, so its footer's figure is masked too.

## Text and catalog

12 new English keys, one with English plural forms, added by a script as one sorted block before the catalog's last
entry; nothing else in the file changed (`git diff --stat`: 55 insertions, no deletions). No other language was
touched. `node ios/scripts/check-catalog-coverage.mjs` on the final build: all 3,276 strings in their catalogs, none missing.

## Tests

- New, in `UrBudgetTests.swift`, `VisualReviewFixesTests` (8 tests): Arabic path drawing (Core Text offsets), amounts
  keeping their parts together and parsing back, lists and changes, the close-account lines (three names and a count,
  plural loan plans), the overdue wording, transfers named after their other end, the Scheduled band's masked
  labels, Compare debts at the minimums. `PlanningTests` checks A6-F71's path; `ImportsTests` A6-F26's title and
  subtitle.
- Changed expectations, for A6-F15 and A6-F59 only: 16 assertions that wrote an amount with a plain space before its
  code or symbol, or "-$0.05", now say U+00A0 or U+2060 (`MoneyTests`, `BankReviewTests`, `ImportYnabTests`,
  `InvestmentsTests`). None was weakened.
- Full suite, `CARGO_INCREMENTAL=0 xcodebuild … test`, on this branch's own simulators (`UrBudget-visualfix-iPhone`,
  iPhone 17, and `UrBudget-visualfix-iPad`, iPad Pro 13-inch M5, both iOS 27.0, created for this and deleted after):
  - iPhone, after the merge: 553 tests, 0 failures (before the merge: 551, 0 failures; the merge brings 2).
  - iPad, after the merge: 553 tests, 0 failures.

## Re-take list

Scenes from `visual/captures.md`. "all" is light, dark, Arabic, large text and amounts hidden where the set has them.

| Scene | Platform and conditions | For |
| --- | --- | --- |
| register-paths | iPhone, iPad: all | A6-F1, A6-F19, A6-F53, A6-F77 |
| register-child-filter, saved-views-menu | iPhone, iPad: all | A6-F1, A6-F19 |
| editor-child | iPhone, iPad: Arabic, large text | A6-F1, A6-F17 |
| editor-split-children | iPhone, iPad: all | A6-F1, A6-F17, A6-F53, A6-F75, A6-F88 |
| category-picker-children | iPhone, iPad: all | A6-F1, A6-F18 |
| payee-default-pair, payee-needs-updating, payee-rule-child | iPhone: all | A6-F1, A6-F59, A6-F71, A6-F96 |
| payee-rules-apply | iPhone: all | A6-F57, A6-F58 |
| forecast-planned-loan-row, forecast-due-now | iPhone, iPad: light | A6-F4, A6-F51 |
| category-delete-replacement | iPhone, iPad: all | A6-F5, A6-F11 |
| category-delete-keep | iPhone: Arabic | A6-F15 |
| account-impact-confirm | iPhone, iPad: all | A6-F6, A6-F13, A6-F14 |
| budget-overview | iPhone, iPad: all | A6-F9, A6-F12, A6-F54, A6-F57 |
| linked-target, category-sheet-loan, loan-details | iPhone, iPad: light | A6-F12, A6-F39, A6-F91 |
| shared-loan-category | iPhone: light | A6-F12, A6-F61 |
| bank-review-schedule-option | iPhone, iPad: light, Arabic | A6-F26 |
| bank-review-suggestion | iPhone, iPad: all | A6-F92 |
| edit-review-reconciled, edit-review-upgrade | iPhone: light, amounts hidden | A6-F31, A6-F93 |
| loan-compare | iPhone, iPad: light, amounts hidden | A6-F36, A6-F48 |
| loan-plan-form | iPhone, iPad: light, amounts hidden | A6-F43, A6-F89, A6-F90 |
| target-forecast-treatment, category-target-editor | iPhone, iPad: all | A6-F89 (and A6-F52 on iPad) |
| subcategory-manager | iPad: light | A6-F52 |
| loan-payment-planned, loan-payment-lines | iPhone: light | A6-F45, A6-F48 |
| loan-details-planner, loan-issues | iPhone, iPad: light | A6-F49 |
| loan-header | iPhone, iPad: light | A6-F50 |
| activity-by-child | iPad: large text | A6-F55 |
| settings-privacy | iPad: all | A6-F56 |
| learn-checkin-reminder | iPhone, iPad: light | A6-F56, A6-F96 |
| confirm-delete-transaction | iPhone: light | A6-F60 |
| pinned-month-categories | iPhone: large text | A6-F62 |
| quick-assign-limit-unassigned | iPhone: all | A6-F76, A6-F95 |
| account-balance-mode | iPhone: all | A6-F94 |
| report-subcategory-rows | iPhone: large text | A6-F97 |
