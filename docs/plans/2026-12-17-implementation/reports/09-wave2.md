# Brief 09 · Widgets and reminders · wave 2 report

[Brief](../09-widgets-and-reminders.md) · [Inventory](../inventory/09.md) · [Wave 1](09-wave1.md) · [Rules](../agent-rules.md)

Requests 48 (B07), 49 (B08), 35 (A22, subcategories) and 36 (loans).

## 1. Branch and commits

Branch `worktree-agent-a33c7e3e74f31bc20`, worktree `.claude/worktrees/agent-a33c7e3e74f31bc20`, fast-forwarded to `bad50ec6` (the tracker commit with 03a, 03b, 04 and 07 wave 2 merged) before any change. Nothing was pushed or merged.

| Commit | What |
| --- | --- |
| `ccbbce10` | Engine: bills, the calendar and funding from the shared occurrences and reservations; loan payments as bills; The usual's configured subcategory and the `widgetUsualChild` read; Recent's subcategory; no daily share for a loan's envelope |
| `43db78dd` | Engine: a month before the budget's first entry has 0 in every category, not an unknown amount (a defect in `funding::reserve`, section 9); X06 on the shared Forecast fixture |
| `ae1d2d70` | iPhone: new snapshot fields, loan bill links, The usual's subcategory checked again at the tap, paths on The usual and Recent, the shared path helper in both targets |
| `725b467b` | Android: the same |
| `238a6609` | iPhone: a loan's envelope isn't Left to spend's own pick (Android's is in `725b467b`) |
| last commit on the branch | Widget contract §8.5–8.6, inventory, this report |

## 2. Delivered

**Engine (`crates/urbudget-core/src/widgets.rs`).**
- **Funding (item 1).** The private `funding()` is gone. A new `owed()` reads `occurrences::read` once, through the calendar's last day (today + 34), and passes the result to `funding::reserve` (07's allocation). Coming up, Next bill, the short-bill nudges and the calendar all read that one result. Missed occurrences are funded first, then each month in due order. A later month's bill uses the carry left after earlier claims. It is short only when its month has an assignment or a posting for that category, and unknown otherwise. The snapshot is calculated with the day (`CalculationContext::new(month, today)`, `engine::calculate_in`), so a linked loan goal's figures match Budget.
- **Bills and calendar (item 2).**
  - **Missed occurrences.** 05's arrears group missed occurrences per schedule or loan. Each still shows as its own bill on its own due date. The group's reserved money goes to the oldest first.
  - **Loan payments.** A schedule linked to a loan plan is a bill that pays the loan (`loanAccountId`). A planned installment's part outside any schedule is its own bill, with no `scheduleId`, the plan's amount, its due date and the loan's category. A blank payee becomes the loan's name. A missed installment's voluntary extra stays open until its month ends and joins the missed minimum as one bill.
  - **What doesn't nudge.** A shortfall that is only the voluntary extra never makes a nudge. Only required amounts fall behind.
  - **What isn't a bill.** Direct transfers stay off the bills and the calendar.
  - **Limits.** Bills keep the 400-per-schedule bound, now per schedule or per loan. The calendar keeps 35 per source and 60 in all.
- **Loan envelopes.** A category with a linked loan goal is `loan: true`. It has no daily share and isn't everyday spending (plan 9.9).
- **The usual (item 3, A22).** Each usual carries `subcategoryId` and `subcategoryName` from `payee_rules::usual_child`, 03b's contract: the explicit rule's or saved default's child for exactly that category, only while active, never from history. A new read, `widgetUsualChild`, checks again at the tap. It answers with the child only while the configured pair still gives exactly the child the widget showed, otherwise null. Quick add's payees stay parent-only.
- **Recent.** Recent rows carry the line's `subcategoryName`, using 03a's `Index::line_child`, archived children included.
- **Reading changes nothing.** B07 checks that the budget is unchanged after a read.

**iPhone.**
- **Snapshot fields.** Optional `Bill.loanAccountId`, `Usual.subcategoryId` and `subcategoryName`, `Recent.subcategoryName` and `Category.loan`. Files without them decode as before.
- **Bill links.** `Bill.link` opens Assign for a short bill, the loan's account for a loan plan's own payment (Scheduled doesn't list it), and Scheduled otherwise. Coming up and Next bill use it.
- **Paths.** `isolate` and `subcategoryPath` moved from `Core/Subcategories.swift` to the new `Core/SubcategoryPath.swift`. That file is compiled into the app and the widget extension and takes the app's bundle and locale. `WidgetContext.path` uses it for The usual's chip and Recent's detail.
- **The usual's tap.** `AddUsualIntent` has an optional `subcategory` parameter. `UsualPurchases.add` asks `widgetUsualChild` through `BudgetStore.query`. It writes `subcategoryId` on the line only when the answer matches; otherwise, or if the read fails, it saves the category alone. "Couldn't add › Open" still opens the editor with the category alone.
- **Loan envelopes.** `daily()` gives a loan's envelope no share for the day. Safe to spend leaves it out unless it's chosen by name, and Left to spend never picks it by itself.

**Android.** The same fields and behaviour:
- `WidgetBill.loanAccountId` and `link`, `WidgetCategory.loan`, `WidgetUsual.subcategoryId` and `subcategoryName`, `WidgetRecent.subcategoryName`.
- `WidgetWords.path` uses 03a's `subcategory_path` resource with the shared `isolate`, in the widget's language. The app's `subcategoryPath` reads `Words`, which a widget process may not have loaded.
- `UsualAddAction.Subcategory` and `UsualAddAction.parameters(usual)`.
- `UsualPurchases.record(…, subcategoryId)`, `child(…)` (the `widgetUsualChild` read through `BudgetRepository.querySnapshot`), and `add` and `tap` with `subcategoryId`.
- `daily`, `safeCategories` and `leftToSpend` handle a loan's envelope as on iPhone.

**Desktop.** It has no widgets and no shortcut for The usual, so item 3 has nothing to do there (as the brief foresaw).

**Reminders (item 5).** No change. The weekly check-in's words are fixed and generic, and no notification reads bills (iPhone `GuideJourney`; Android `WeeklyReminder`, and the shopping run in `WidgetWork`, which shows a category's money). The wave-1 reminder tests pass unchanged on both phones.

## 3. Contracts

- **Snapshot keys (camelCase, all optional):**
  - `upcoming[].loanAccountId`; `scheduleId` is absent for a loan plan's own payment
  - `categories[].loan` (written only when true)
  - `usuals[].subcategoryId` and `subcategoryName`
  - `recent[].subcategoryName`

  Documented in `docs/plans/2026-12-02-widgets.md` §8.5 (funding) and the new §8.6.
- **New read:** `query_budget` → `{"method":"widgetUsualChild","params":{"payee","categoryId","accountId","subcategoryId"?}}`. It answers `{"subcategoryId": "<id>" | null}`. A missing payee, category or account is refused.
- **Rust:**
  - `occurrences::Missed { due_date, remaining }` and `Arrears.missed: Vec<Missed>` (`#[serde(skip)]`, oldest first)
  - `funding::reserve(&Budget, &CalculationContext, &Occurrences)`; `funding::reservations` now calls it
  - `widgets::usual_child_request(&Budget, &Value)` and `widgets::usual_child(b, payee, category, account, intended)`
  - new fields `Bill.loan_account_id`, `WidgetCategory.loan`, `Usual.subcategory_id` and `subcategory_name`, `Recent.subcategory_name`
  - `widgets::Funding` keeps its three cases
- **iPhone:**
  - `isolate(_:)` and `subcategoryPath(_:_:bundle:locale:)`, whose defaults keep the app's old calls unchanged
  - `WidgetContext.path(_:_:)` and `WidgetSnapshot.Bill.link`
  - `AddUsualIntent.subcategory`
  - `UsualPurchases.add(payee:amount:account:category:subcategory:store:)` and `UsualPurchases.child(_:payee:account:category:store:)`
- **Android:**
  - `WidgetBill.link` and `WidgetWords.path(category, subcategory)`
  - `UsualAddAction.Subcategory` and `UsualAddAction.parameters(usual)`
  - `UsualPurchases.child(repository, budget, intended, payee, accountId, categoryId)`

## 4. Shared-file edits

- **`crates/urbudget-core/src/occurrences.rs` (05):**
  - new `Missed` struct and `Arrears.missed` field (not serialized)
  - one `missed.push` in each of the two arrears branches, plus `missed: vec![]` in both constructors
  - the one test literal that compares an `Arrears` now lists its two occurrences
- **`crates/urbudget-core/src/funding.rs` (07):**
  - `reservations` split into `reservations` plus `pub fn reserve(…, &Occurrences)`, using `occ.through`; the allocation itself is unchanged
  - the `available` closure answers 0 for a category in a month before the history's first month (the fix in section 9)
- **`crates/urbudget-core/src/commands.rs`:** one `widgetUsualChild` read arm, and its name added to `every_method_has_one_home_and_unknown_ones_are_refused`.
- **`ios/UrBudget/Core/Subcategories.swift` (03a):** `isolate` and `subcategoryPath` removed (8 lines) and replaced by a one-line pointer to `SubcategoryPath.swift`. The functions are unchanged for every caller.
- **`ios/UrBudget.xcodeproj/project.pbxproj`:** `SubcategoryPath.swift`, added by hand with no xcodegen. That is one file reference, one Core group entry, and two build files with two Sources entries (app `8A8B1A52…`, widget extension `F2B619A8…`).
- **`ios/project.yml`:** `UrBudget/Core/SubcategoryPath.swift` added to the widget extension's sources.
- **`docs/plans/2026-12-02-widgets.md`:** the §8.5 funding bullet rewritten, and the new §8.6.
- **Not edited:** no `*.xcstrings` file, no `strings.xml` (no new Android strings), and no desktop file.

## 5. Checks

| Check | Result | Evidence and figures |
| --- | --- | --- |
| **B07** Dec 30 → Jan 1 known, partial and unknown | **passed** (Rust, iOS through the engine; Android reads the same keys) | Rust `b07_a_january_bill_seen_on_december_30_is_known_partial_or_unknown`. Seen on 30 December: Bills has 100.00 left in December, a 70.00 claim is due 31 December (funded), and a 90.00 bill is due 1 January. **No January money:** `later` / `unknown`, no shortfall, no nudge; the shared reservation holds 30.00 for it (`Unknown`). **20.00 assigned in January:** 100 carried + 20 − 70 = 50 available, so it is `short` by 40.00, with one nudge (`jan`, 40.00, due 2027-01-01). **60.00 assigned:** `funded`, no nudge. **200.00 left in December and no January money:** `funded` from the carry. Reading leaves the budget unchanged. iOS `testB07ADecember30BillAcrossTheMonthEnd` runs the same budget through the FFI engine: "later 0 unknown nil", "short 4000 short 4000" (nudge 4000), "funded 0 funded 0"; the widget shows "Next month", then the 40.00 shortfall in the budget's format followed by "short". |
| **X17** funding parts of section 8.5 (Dec 30, carry, December claims, January assignment, 3/7/14) | **passed** (Rust); wave 1's parts still pass | Rust `x17_on_december_30_warnings_and_counts_follow_the_shared_funding`. Bills has 100 in December and 20 in January; Other has 5 in January; Spare has no January money. Due: 70 Bills on Dec 31, 90 Bills on Jan 1, five 10.00 Spare bills on Jan 2 (all unknown), nine 10.00 Other bills on Jan 5. **3 days:** warns `jan` only, 0 more. **7 days:** `jan`, `other1`, `other2` (40.00, 5.00, 10.00), 7 more. **14 days:** the same as 7. Coming up is the same in all three windows: 8 listed and 8 more (16 bills). The five unknown Spare bills come first by date and never crowd out a shortfall. Wave 1's nine-bills, fifth-occurrence, window and older-cache tests pass unchanged. "A settings change rebuilds the cache before display" is unchanged from wave 1 and not observed on a device. |
| **X06** widget part (original due dates, prior cash once, agreement with Forecast, target and reservations) | **passed** (Rust, iOS through the engine) | **Rust `x06_a_missed_december_bill_and_loan_payment_agree_with_the_forecast_target_and_reservations`** (a 350/450 loan plan first due Dec 20; a 90 power bill due Dec 18; neither paid; on Jan 2, January has 500 for Auto and 90 for Power): <br>• **Coming up:** Power, due 2026-12-18, funded 90.00; the loan's missed 350.00, due 2026-12-20, funded. Both are dated today. <br>• **Reservations:** the same two groups are funded (90 and 350, earliest Dec 20). January's power bill is short 90; January's 450 loan payment has 150 reserved and is short 300. <br>• **Calendar:** today, Car loan 350 and Power 90; Jan 18, Power 90 short; Jan 20, Car loan 450 short. No nudge, because both January shortfalls fall after the 14-day window. <br>• **Forecast due now:** power −90.00 due Dec 18 and loan −350.00 due Dec 20, both counted on Jan 3. <br>• **Effective target:** arrears 350, required 350, unscheduled extra 100, unmet required 200, unmet optional 100. The widget's `needed` and `targetRequired` for Auto equal the engine's. <br><br>**Rust `x06_the_shared_forecast_fixture_on_the_widgets`** (`shared/fixtures/forecast-due-now.json` on Dec 17, with December's Phone 100, Rent 1,000, Auto 200): <br>• Three missed Phone Co bills (Oct 10, Nov 10, Dec 10): two funded, the third short 50. Rent 1,000 funded. <br>• The linked `car-transfer` 350 (Dec 20, `loanAccountId` car) is short 150. The plan's 100 extra (Dec 20, no schedule) is short 100. <br>• Nudges: phone 50 (due Dec 10) and car-transfer 150. The all-extra shortfall makes none. <br>• The salary and the move to savings are not bills. The Forecast's due-now phone group has 3 occurrences from Oct 10 to Dec 10, −150. <br>• With no money anywhere, every bill is short (not unknown): 5 warnings, 3 shown and 2 more. <br><br>iOS `testTheEnginesBillsCarryLoansAndTheSharedFunding` decodes the same six rows and two nudges through the FFI engine. The extra's link is Assign 100.00, Auto is `loan: true` with no daily share, and the calendar has each loan payment once and the transfer not at all. The GUI step is not run (lead). |
| **B08** widget part (late bills keep their own due date) | **passed** (Rust, both phones) | Rust `missed_occurrences_share_their_groups_money_oldest_first`: Rent 90.00 missed on Nov 18 and Dec 18; Bills has 120.00; seen Dec 19. The Nov 18 bill is funded and the Dec 18 bill is short 60.00. Both appear on the calendar today, the second marked short. Wave 1's `a_missed_bill_keeps_the_day_it_was_due` passes on the new code. The iOS and Android wave-1 overdue tests pass unchanged. |
| **A22** The usual, Quick add, snapshots, archived setting | **passed** (Rust; iOS through the store and engine; Android plumbing with a stand-in engine); desktop has no shortcut | **Rust `the_usual_takes_only_the_explicit_active_pair_and_a_tap_checks_it_again`** (fixture `subcategories.json`): <br>• The Blue Bottle rule (Food & Drinks › Coffee) gives the usual Coffee, although its purchases were saved under Groceries. Kiosk has nothing configured, so the category alone, although its purchases had Coffee. <br>• Quick add's payees have no `subcategoryId`. A rule for another category gives no child. <br>• At the tap: Coffee shown and Coffee held → Coffee. Shown without one → none. Archived before the tap → none on the usual and at the tap. Rule changed to Groceries → none (never Groceries). Another category's child → none. <br>• A saved default's pair counts like a rule. A missing parameter is refused. <br><br>Rust `recent_shows_a_lines_own_subcategory`: rows show Old label (archived), Coffee, or none. <br><br>**iOS `testAUsualSavesItsSubcategoryOnlyWhileTheRuleStillGivesIt`**, with the real store and engine: Coffee is saved, none stays none, Lunch becomes none, a rule changed to Groceries saves none for Coffee and Groceries for Groceries. iOS also checks old and new decoding and `AddUsualIntent(usual).subcategory`. <br><br>**Android `aUsualKeepsItsSubcategoryOnlyWhileItStillHolds`** (the read's parameters, the answer honoured, a changed answer, none shown, a failed read), `theRecordCarriesASubcategoryOnlyWhenGivenOne`, `theUsualsButtonCarriesTheSubcategoryItShowed`, and `loanBillsSubcategoriesAndLoanEnvelopesAreReadAndEarlierFilesStillAre`. <br><br>The archived case runs in Rust only. Neither phone's tests archive a child through its store. |
| **Item 2** loan payments as bills | **passed** (Rust) | `a_planned_loan_payment_is_a_bill_with_its_planned_amount_and_due_date`: on Jan 15, 450.00 due Jan 20 from Auto, no schedule, payee "Car loan". With Auto at 400, it is short 50 (all extra) and there is no nudge. With 300, there is a nudge for 150. The calendar has it once. `a_linked_schedule_and_the_plans_extra_are_each_one_bill`: the linked schedule's 350 (Jan 18) is funded and the extra 100 (Jan 20) is short 50; the transfer to savings is not a bill. `a_missed_installment_is_one_bill_with_its_open_extra`: on Jan 25, one 450 bill due Jan 20, short 50, no nudge; with 300, a nudge for 150. |

## 6. Tests run

| Area | Command | Result |
| --- | --- | --- |
| Rust | `cd crates && CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` | 1,335 passed, 1 failed, 3 ignored. Base 1,325 plus 10 new widget tests. The one failure is the expected `i18n::tests::every_message_in_the_code_is_translated…` (03a/04 messages; none of this branch's). |
| Tauri adapter | `cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml` | ok; one dead-code warning in `desktop/src-tauri/src/updates.rs` from before |
| Android JVM | `cd android && JAVA_HOME=/opt/homebrew/opt/openjdk@21 ANDROID_HOME=… NDK_HOME=… bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` | 696 run, 695 passed, 1 failed. Base 692 plus 4 new. The failure is the expected `StringResourcesTest.everyStringIsTranslated`; no key of this branch's is in it. |
| iOS | `xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination id=<UrBudget-09w2, iPhone 17, iOS 27.0> -derivedDataPath build/dd CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- test` | 498 passed, 0 failed. Base 492 plus 6 new. Run again after the last iOS commit: 498 passed. |
| Desktop | not run: no desktop file changed | — |

No new translation-coverage failures. This branch adds no Rust `t!` message, no Android string and no new iOS key; the reused keys are listed in the inventory.

## 7. UI references

| Surface | Platform | Reference and reuse | New component |
| --- | --- | --- | --- |
| The usual chip, second line | both | The same chip. The path text is 03a's ("Food & Drinks › Coffee"); the amount still goes through `money`/`figure`, so "Hide amounts" still masks it | none |
| Recent row detail | both | The same row; the category becomes its path when the line has a subcategory | none |
| Coming up, Next bill, calendar | both | The existing bill rows; a loan's bill is a row like any other, with the loan's name as payee | none |
| Loan bill tap | both | `WidgetLink.account` / `AppLink.Account`, as the Accounts widget's rows use | none |

These were checked in code only, with no screenshots (the lead runs visual checks). Right-to-left: each name in a path is isolated by the shared helper, and amounts keep their own isolation.

## 8. Outstanding work

- **Visual checks (lead):**
  - a loan bill and its link
  - a path on The usual and Recent, in Arabic and at large type
  - The usual's tap after the rule changed (the category alone is saved)
- **The archived case through the phones' stores:** exercised in Rust and by the engine read only. The Android tap is exercised with a stand-in engine on the JVM, since unit tests there have no native engine.
- **X06 GUI step and X09:** as before (lead or device).
- **Plan wording for the lead:** a missed installment's open extra is shown inside the missed bill (450 due Jan 20), not as a second row. Its shortfall never nudges. Plan 8.5 doesn't say how to show it; I chose this so the obligation appears once.

## 9. Defects found elsewhere

- **Fixed (07's `funding::reserve`):**
  - **What was wrong:** the history used for Available starts at the budget's first assignment or transaction. In a budget with only schedules, the as-of month therefore had no summary, and every bill was `Unknown` instead of short. The widgets said short before this branch, so switching to the shared reservations would have regressed them.
  - **The fix:** a category's Available in a month before the history starts is 0.
  - **The test:** `x06_the_shared_forecast_fixture_on_the_widgets`, the no-assignments case.
- **Not fixed (project file):** `ios/project.yml` doesn't list `UrBudget/Widgets/WidgetMore.swift` among the widget extension's sources, though `project.pbxproj` compiles it there. An xcodegen run would drop it from the extension. This dates from before this branch.
- **Still open from wave 1:** Android's `ComingUpWidget` lists `data.upcoming` without Next bill's date filter, so with an earlier app's file it can list a past funded bill.
