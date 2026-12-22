# Phone screenshot fixes: the review of the release's phone captures

Requests 35 and 36. The review of the release's iPhone, iPad and Android captures under `reports/release-2026-12/after/` found 11 defects. Some captures came from older commits (`eed6a65d`, `e81b3c38`), so each one was checked against the current code first. The base is the release head `1b3ac58f`.

All data is synthetic: the release seed from `scripts/screenshots/release-seed.mjs`. Simulators were my own, an iPhone 17 and an iPad Pro 11-inch (M5), deleted afterwards. Android ran as the `.phonefixes` debug copy on `emulator-5556`, and no device setting was changed there (see the Android notes at the end).

## Branch and commits

**Branch:** `worktree-agent-a04617f36b7e41d26`, based on `1b3ac58f`.

| Commit | Items |
| --- | --- |
| `5a4c7201` | 3: loans, in the engine and on iPhone and iPad |
| `e4316db1` | 1 and 5: register dates and split chips |
| `9279c30e` | 6: the split editor's fields |
| `12ad2462` | 9: Android SMS chip |
| `793feeb7` | 11: Android category list at large fonts |
| `eba42081` | 2, 7 and 4: budget status, group menu, list ends |
| (the commit that adds this file) | Report and inventory |

## Summary

| # | Item | Verdict | Fix | Evidence |
| --- | --- | --- | --- | --- |
| 1 | Register filter dates in the wrong format | Real | Budget's date format | Unit test, iPhone and iPad captures |
| 2 | Loan status cut on iPhone | Real | The status wraps whole | iPhone capture |
| 3 | Loan issues list and reservation colours | Real | Engine and iOS | Rust and iOS unit tests, iPhone capture |
| 4 | iPad add button over list ends | Not reproduced at this build; hardened | End room sized from the button | iPad captures at each list's end |
| 5 | iPad split chips cut | Real | A split's chips always stack | iPad captures |
| 6 | Dark split editor fields black | Real | The forms' field colour | iPhone capture |
| 7 | Group "···" touching the name at large text | Real | Menu box scales with text | iPhone and iPad captures |
| 8 | Arabic import review without the detail line | Stale | None | iPhone Arabic capture |
| 9 | SMS row "No subcategory" beside a subcategory | Real | Worded as the action | Emulator capture |
| 10 | Spending ring cuts a group's name | Stale | None (fixed by `93970f8d`) | Emulator capture |
| 11 | Category picker cuts a long subcategory at 2.0 | Real | Names wrap whole | Instrumented test |

## iPhone and iPad

### 1. Register filter dates (real)

`RegisterFilterWords.range` wrote "1 Dec 2026 – 31 Dec 2026" with `Dates.shortDay`. The filter line used its own copy of the same function. At large text the line broke inside a date ("31 / Dec 2026").

Both now use `Money.date`, the budget's date format ("12/01/2026 – 12/31/2026", and "From …" or "Through …" for an open range). Arabic keeps such a date left to right, as everywhere else. The keys "From %@" and "Through %@" are unchanged.

- Files: `ios/UrBudget/Screens/Transactions/RegisterFilterBar.swift`, `TransactionsList.swift` (`dateRangeLabel`).
- Test: `RegisterFilterBarTests.testACustomRangeUsesTheBudgetsDateFormat` (mdy and dmy budgets).
- Captures: `register-child-filter*` on iPhone and iPad.

### 2. Loan status cut at normal size (real)

`CategoryLine` limited a category's status to two lines with a 0.9 minimum scale. That cut "$230.00 more needed, overdue since November 28th" before its date.

The status now wraps as far as it needs, as the desktop's does: `fixedSize(horizontal: false, vertical: true)`.

- File: `ios/UrBudget/Screens/Budget/BudgetView.swift`.
- Captures: on iPhone, a scratch scene scrolled to the row (light and dark). The status now reads "$230.00 more needed, / overdue since / November 28th". The sheet's copy (`shared-loan-category`) already wrapped.

### 3. Loan issues list (real, in the engine and in iOS)

**Needs a look.** `loan_timeline::build` raised `OpenOccurrence` ("The transfer due … hasn't been recorded yet") for any open linked occurrence once a payment covered its installment. That included January's transfer on 18 December: the Auto Loan's December 5 payment covers the October installment, and the plan pairs installment *n* with the *n*th transfer.

The review is now raised only once the occurrence's date is on or before the timeline's as-of date. Spec 9.5 still holds: `loan_writes::linked_occurrence` reads the timeline as of `max(date, due)`. From the transfer's date, the review exists, so automatic entry still holds the occurrence for the answer and never posts it a second time.

**Colours.** iOS coloured a reservation line in the warning colour when it was short *or* when it carried its installment's `overdue`. A later transfer that pays a late installment carries `overdue`, so two "not known yet" lines differed (01/05 grey, 02/05 orange). It now warns only when short, as desktop (`LoanPlanner.tsx`) and Android (`LoanPlanner.kt`) do (A6-F44): `LoanQuote.reservationWarns`.

- Files: `crates/urbudget-core/src/loan_timeline.rs`, `ios/UrBudget/Screens/Planning/LoanPayoffViews.swift`, `LoanPlannerView.swift`.
- Tests:
  - `loan_writes::tests::a_linked_transfer_is_asked_about_only_from_its_date_and_held_for_the_answer_then`. It fails without the fix. It checks no review on the 12th, the review on the 18th and the 25th, and that `applySchedules` through the 18th holds the occurrence.
  - `LoanPayoffTests.testOnlyAShortReservationWarns`.
- Rust run: `cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` passed 1526 tests. Two failed, and both are pending-translation checks unrelated to this change:
  - `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`: Arabic for `explain.rs` messages.
  - `search::intents::tests::every_locale_has_phrases_for_every_intent`: "Gemini's localization pass".
- Captures on iPhone:
  - `loan-details-planner` and `loan-issues`: Needs a look now lists the interest review and the 12/05/2026 transfer, and no longer the 01/05/2027 one.
  - A scratch scene at the Payoff plan: both "not known yet" lines are grey.

### 4. iPad add button over list ends (not reproduced at this build; hardened)

The 13-inch captures were taken at an older commit. In `category-delete-replacement*.png` the budget's last buttons sit 63 points above the screen's foot, under the button, which ends 81 points up. That means the list there ended at the screen's edge, under the home indicator, which the button keeps above.

At this build, on the iPad Pro 11-inch at each list's end, the last row stops about 50 points above the button. That was checked:

- on the budget, with and without an inspector docked;
- on Accounts, at default and large text.

The button still sat only 4 points clear on the iPhone (a 64-point end row against 12 + 48). So the end room is now one value derived from the button: `AddTransactionButton.listClearance` = 12 under it + 48 tall + 20 for a home indicator a list's end may reach under + 12 between. The budget, Accounts and the register all use it (they had 64, 56 and 64).

- Files: `ios/UrBudget/App/UrBudgetApp.swift`, `BudgetView.swift`, `AccountsView.swift`, `TransactionsList.swift`.
- Captures: `end-budget`, `end-delete` and `end-accounts` on iPad, default and large, before and after. The budget's last buttons end at 1084 points of 1210 before and 1055 after. The button's top is at about 1135.
- Not checked on the 13-inch iPad: the brief allowed only an iPhone 17 and an iPad Pro 11-inch simulator. The new room covers the 13-inch case from the arithmetic above, but it has not been seen there.

### 5. iPad split chips (real)

`ViewThatFits` picked the one-line layout whenever the chips' ideal widths fit beside the account name, whose ideal width is 0. In Arabic, and with amounts hidden, the masked figures are short enough for that. An `HStack` then shares its width evenly among what can shrink, so each chip got its share and was cut ("Groceries › Prod…") while the row had room.

Now:

- A split's chips (`TransactionLine.parts` not empty) always stack one per line, as the English capture showed, in every condition.
- Other chips stay on one line only while they fit whole: `fixedSize()` in the one-line layout, so the account name gives way, never a chip.

- File: `ios/UrBudget/Screens/Transactions/TransactionsList.swift` (`TransactionRow.chipsInline`, `chipsStacked`).
- Captures: `register-child-filter` on iPad (default, large, hidden) and iPhone (default, dark, large, hidden, Arabic). Each shows the matching line's chip, then "+2", then the reimbursement chip, one per line.
- Left as it was: on iPhone at the largest text, a chip wider than the screen ("Groceries › Produce $27.…") is still cut at the row's width, as in the release capture. A chip is one line by design; that case is not the reported one.

### 6. Dark split editor (real)

`.textFieldStyle(.roundedBorder)` draws iOS's own field background, which is black in dark mode on the full-screen form. The split lines now use `FilledFieldStyle` (`.filled`): a box in `Color.insetBackground`, "a field or band one step in from a card", matching Android's field fill. That gives grey on white in light and navy on navy in dark. A masked amount's mask uses the same inset (`FilledFieldStyle.inset`). The schedule editor's split lines had the same style and changed too.

- Files: `ios/UrBudget/UI/Components.swift`, `AmountPrivacyViews.swift`, `Screens/Transactions/TransactionEditor.swift`, `Screens/Planning/ScheduleEditor.swift`.
- Captures: `editor-split-children-dark` and `editor-split-children` on iPhone.

### 7. Group "···" at large text (real)

The group menu's glyph scales with Dynamic Type, but its box was a fixed 24 × 28 points. At accessibility sizes the glyph spilled out against the name ("Monthly Bills···"). The box is now `@ScaledMetric(relativeTo: .footnote)`: 24 × 28 at the default size, growing with the glyph, so the gap stays.

- File: `ios/UrBudget/Screens/Budget/BudgetView.swift` (`GroupHeader`).
- Captures: `budget-overview-large` on iPad. Before, it read "Monthly Bills···" with no gap; after, it reads "Monthly Bills ···", with the gap the default size has. Also `end-delete-large` on iPad.

### 8. Arabic import review (stale)

`bank-review-schedule-option-ar.png` was taken at 02:40. `6a00b1ca` (04:00, A6-F26) added the detail line under "Add as the scheduled transaction" in the menu. The English capture at 12:51 shows that line. At this build the Arabic menu shows it too, under the option: the schedule's payee, then "due 17/12/2026". No change.

The option's title and the word "due" are still in English in Arabic. They are among the strings waiting for the release's translation pass, which is not part of this work.

- Capture: `bank-review-schedule-option-ar` on iPhone.

## Android

### 9. SMS row "No subcategory" (real)

The chip is a button: it adds the text under its category alone (`SmsSubcategoryPick.ParentOnly`) rather than the payee rule's subcategory. Beside "Coffee & Cafés › Bakery" it read as a statement that contradicted the path. It is now worded as the action: "Clear subcategory" (`sms_label_none`, English only, not translated anywhere yet). It sits beside "Change", which opens the editor to choose another. See the [inventory](../inventory/phone-screenshot-fixes.md).

- Files: `android/app/src/main/res/values/strings.xml`.
- Capture: `sms-row-subcategory-chips` on emulator-5556.
- `StringResourcesTest`: 5 of 6 tests pass. `everyStringIsTranslated` fails for the known untranslated keys (this key was already among them). No key was added.

### 10. Spending ring centre (stale)

`93970f8d` (13:02, after the 03:35 capture) made `DonutMiddle` keep a group's name whole. That commit is `LargeTextFitTest`'s fix and is in this build. With Everyday Spending picked at default size, the middle now reads "$506.55 / Everyday Spending / 21.3%": the name whole on its line, the share under it, at the same size.

- Capture: `ring-group-selected` on emulator-5556. The scene's own steps landed on Category view, because the seed opens there, so a scratch scene chooses Group first.

### 11. Category picker at font scale 2.0 (real)

`ChoiceRow` limited a choice's name to two lines with an ellipsis, so "Organic fruit and vegetables from the Saturday farmers' market" stopped at "…from the Sat…". Names now wrap whole, as in the subcategory manager. This covers categories and subcategories.

- File: `android/app/src/main/java/app/urbudget/nativeapp/ui/SubcategoryViews.kt`.
- Test: `CategoryPickerLargeTextUiTest.aLongSubcategoryNameWrapsWholeAtTheLargestFont`, a new instrumented test. It renders the picker in place at font scale 2 through the composition's own `Density`, so no device setting changes. It asserts that the name's text layout has no overflow and more than two lines. It passed on emulator-5556. It was not run against the old code; with `maxLines = 2` the layout has two lines and overflows, so both assertions would fail.

## Strings

One English string changed (`sms_label_none`), and none were added. See the [inventory](../inventory/phone-screenshot-fixes.md).

## Notes on running

- **Android.** `emulator-5556` was in use by another session (`app.urbudget.searchchecks` in front), so nothing device-wide was changed: no clock, night mode, font scale or display size. The captures ran with a copy of `visual-android.mjs` that only sets the `.phonefixes` copy's own language. The 2.0 check is the in-process test above. A second, read-only emulator was tried first and abandoned: its system server kept dying under the machine's load, which reached a load average of about 1000.
- **iOS.** The targeted classes `RegisterFilterBarTests` and `LoanPayoffTests` passed on my iPhone 17 simulator, 13 tests on the final build.
- **Captures.** All were taken with `scripts/screenshots/visual-ios.mjs` and the release seed, at this branch's code. Scratch scenes reached what the release scenes don't show: list ends, the budget's loan row and the plan's reservation lines. None of the captures are kept in the repository.
