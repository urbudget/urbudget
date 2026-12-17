# 04 · Imports, integration pass · wave 3 report

## 1. Branch and commits

Branch `worktree-agent-abd2c2484958fb2d2`, worktree `.claude/worktrees/agent-abd2c2484958fb2d2`. It starts at `bad50ec6`, fast-forwarded as the brief asked. Nothing was pushed or merged anywhere else.

| Commit | Summary |
| --- | --- |
| `5929e27f` | A lender's row on a planned loan's account is a charge of unknown period; the 31-day guard in `loan_payments_added` is gone (Requests 36, 44) |
| `e9bd6445` | Imports take a child only from an explicit rule or the refund's saved purchases; bank categories give none (Request 35) |
| `11ebd81c` | Imports use a lender's interest row as its installment's statement (`useStatement`); X05 and seven-day review tests (Requests 36, 44) |
| `521e5213` | Bank connection and brokerage imports answer with their review when they need approval (Request 45) |
| `25bcb479` | Android: bank texts pick their subcategory in the row's editor; imports ask before changing protected entries; statement line (Requests 35, 36, 44, 45) |
| `a53a9415` | Desktop: a lender's row says which installment's statement it is (Requests 36, 44) |
| `db955420` | Imports offer a schedule's unentered occurrence for the person to confirm (Requests 36, 44) |
| `19553248` | Desktop: a row may be added as a schedule's unentered occurrence (Requests 36, 44) |
| `cce82622` | A bank text's row offers no lender's statement or schedule occurrence (Requests 36, 44) |
| `914b1ca8` | iPhone: imports ask before changing protected entries; statement line; schedule occurrence option (Requests 36, 44, 45) |
| `14cf5bea` | Android: a row may be added as a schedule's unentered occurrence (Requests 36, 44) |
| this commit | This report and the text inventory |

## 2. Delivered

**1. Pickers in imports**
- **Android bank texts.** 03a's picker is wired in two places.
  - **The row's editor.** The bank text's `TransactionDialog` stays parent-only (`allowSubcategories = false`). Its `extraFields` carry `SubcategoryReviewPicker(picked, ruleChild)`. What the picker is left at is stored with the row for the category the editor saves (`SmsBatch.labelled(item, pick, category)`), through `smsReviewPick` and `smsEditorPick`. The rule's suggestion stays the picker's "suggested" value.
  - **The row.** A **Change** chip sits beside the row's "Category › Subcategory" chip. It opens the editor and is spoken as "Change subcategory". It shows only on a row to add (not a match, split or transfer) whose category has active children.
- **Desktop and iPhone.** Their import reviews (`BankImport.tsx`, `BankReview.swift`) offer no category choice at all, only the action, a rename and the refund line. There is nothing to put a picker in, so nothing was added. Bank texts exist only on Android.

**2. 03b's evidence for additions (A17, A18)**
- **Explicit rules on added rows.** A row added from a file, SimpleFIN or IBKR gets its child only from an explicit payee rule, through 03b's `workflows::apply_payee_rules`, and only into an empty line. A row matched to an entered transaction keeps that transaction's own label. Manual entry (`saveTransaction`) fills the same gap from the same rule, keeps a chosen category, and adds nothing with `keepCategory`. An archived child gives the parent alone.
- **Refund offers.** A refund takes its child from `payee_rules::refund_child` over the saved purchases, when they agree. A purchase that exists only as a file row gives no child.
- **Bank categories.** A bank's own categories never become a category or child. This is tested with Danske (DKK) and Boursorama (EUR) files whose category and subcategory columns name existing ones.

**3. X05 with 05's writes**
- **Whole batch.** `bank_import::apply` adds every row first. Then it uses each lender's statement (below), then calls `loan_writes::generate_for_new` once with the payment IDs this import added. A matched, skipped or earlier row is never passed (the lead's rule). Each installment's coverage and cost are worked out over the whole batch: two payments in one file charge each installment once.
- **Seven-day installment review.** An unmarked payment within seven days before a later due date is left unallocated and uncharged. 05's timeline raises `Review::NextInstallment` for it. Answering with `loanRematch` charges that installment once, and doing it again changes nothing.
- **Statements (`useStatement`).**
  - **Offer.** On a planned loan's own account, a new debit near exactly one due date carries `statementCharge`, when it is the only such row for that installment and the installment has no statement yet. The offer gives the components (interest, fees, escrow), the generated estimates it replaces, and what they came to.
  - **Apply.** Imported as new, the row is checked against the budget as it is now (a difference is 01's "Review it again"). It is then saved with `loan_writes::repair_charge` (`action: "useStatement"`), so the lender's own row, date and bank identity are kept in the estimate's place.
  - **Components.** They come from the estimate when its total matches. On a loan with no fees or escrow, the whole amount is interest. Anything unclear offers nothing, and the row stays a charge of unknown period that 05's timeline asks about (`UnknownCharge`).
  - **Order.** A statement imported before the payment means the payment estimates nothing more.
- **Classifier defect (05's).** A lender's row on a planned loan account is now a charge whose period is unknown (`Evidence::LenderRow`), from the plan's effective month. Because of that, the import's 31-day guard was removed.
- **Schedule links, confirmed apart from matching.** A row may be the next unentered occurrence of a saved schedule. The conditions:
  - the schedule is on this account, not paused, and not a loan plan's own;
  - the row has the exact signed amount and transfer;
  - the occurrence is due within three days;
  - this is the only occurrence that fits the row, and no other row fits that occurrence.

  Such a row carries `scheduleLink`. It is never suggested. The person chooses **Add as the scheduled {payee} due {date}** (the `schedule` action), on desktop, iPhone and Android. Applied, the row is added as that occurrence (`scheduleId`, `scheduledDate`, and the schedule's category and child when it has none). The schedule moves on, and a one-time schedule ends. The link is checked again at apply. A loan plan's own linked schedule is confirmed through 05's `OpenOccurrence` review on 06's loan screen instead. Bank texts offer neither statements nor schedule links: they decide add, match or skip one text at a time.
- **X05 scenario.** A $450 installment has a linked $350 schedule, and $150 is paid against the occurrence. Matched from a bank file, then seen again from another source, it leaves $200 required, $100 voluntary and $200 on the occurrence. There is one interest charge, no second transfer and no duplicate warning, and the schedule posts only the $200 it still holds.

**4. Classifier defect.** Done in `5929e27f` (above).

**5. F05 in imports.** Every import flow on every client now shows 01's review when the engine refuses with `CONFIRM_RECONCILED:` or `CONFIRM_UPGRADE:`. With approval it saves with the review's key. Declined, nothing is saved.
- **Already covered by 01's review.** File and assistant imports (`bankApply`) and bank texts (`smsBatchApply`) are commands, so they already went through 01's reviewed path: desktop `transform`, iPhone `repository.command`, Android `runCommand`.
- **Services.** `simplefin_import`, `ibkr_apply` and `ibkr_import` now answer `{review}` with nothing saved (`Runtime::save_reviewed`). They save when sent again with `approval: {previewKey}`.
  - Desktop already sends them through `transform` → `commitReviewed`.
  - iPhone sends them through the new `BudgetStore.importService`, which holds the request, shows the review and resends with the key.
  - Android sends them through `EditReview.untilApproved` in `BudgetViewModel.service`.
- **Not prompted.** The iPhone's daily background IBKR apply (`Holdings.swift`) stays a plain service call: a review reply saves nothing, so it waits for the next visible update.
- **Untouched.** The transfer-side question (defect 3 of wave 2) is left to the sync/storage agent, and `reconciled.rs` is unchanged.

**Privacy.** The only figure added is the replaced estimate. It goes through desktop `money()` (`format.ts`, masked while amounts are hidden) and `Money.format` on both phones, which are brief 10's masking helpers.

## 3. Contracts published

**Rust, `crates/urbudget-core/src/bank_import.rs`**
- `Row.statement_charge: Option<StatementCharge>` (`statementCharge`, omitted when none).
- `pub struct StatementCharge { due_date, interest, fees, escrow, replaces: Vec<String>, estimated }` (camelCase on the wire).
- `Row.schedule_link: Option<ScheduleLink>` (`scheduleLink`, omitted when none).
- `pub struct ScheduleLink { schedule_id, scheduled_date, payee }`.
- New choice action `"schedule"`. It is valid only for a row whose `scheduleLink` the review offered and that still holds. An unoffered `schedule` is refused with "Review every imported row before saving.", and a stale one with 01's "Review it again".
- Rule for clients: send `statementCharge` and `scheduleLink` back unchanged with the row. A statement offer that no longer matches is refused as stale.

**Rust, `crates/urbudget-core/src/loan_charges.rs`** (05's file)
- `Evidence::LenderRow` and `pub fn lender_row(t)`.
- `ChargeIndex::new` records a lender's debit on a planned loan account, from the effective month, as a charge of `ChargePeriod::Unknown`.

**Rust, `crates/urbudget-services/src/runtime.rs`**
- `simplefin_import`, `ibkr_apply` and `ibkr_import` take an optional `approval: {previewKey}`. A change needing review answers `{"review": …}` (01's preview, nothing saved).

**Desktop**
- `bridge.ts`: `BankRow.statementCharge`, `BankRow.scheduleLink` and `type StatementCharge`.
- `BankImport.tsx`: exported `statementChargeText(charge)` and `scheduleLinkLabel(link)`. The row option id is `schedule`.

**iPhone**
- `BudgetStore.importService(_:_:)` and `BudgetRepository.importService(_:_:)`.
- `BankReviewRow.statement`, `BankStatementText.statementCharge(_:currency:)` and `BankStatementText.scheduleLink(_:)`. The option id is `schedule`.

**Android**
- `EditReview.reviewedImports` and `EditReview.untilApproved(first, request, ask, send)`.
- `BankReviewRow.statement`, `statementChargeText(charge, currency)` and `scheduleLinkLabel(link)`. The option id is `schedule`.
- `smsReviewPick(label)` and `smsEditorPick(pick, category, budget)`.
- `SmsBatch.labelled(item, pick, category)`, which now takes the category the editor saves.
- `SmsRowNames.withChildren`.

## 4. Shared-file edits

| File (owner) | Hunk |
| --- | --- |
| `crates/urbudget-core/src/loan_charges.rs` (05) | `Evidence::LenderRow`, `lender_row`, `planned_accounts`, the lender facts in `ChargeIndex::new`, and one test. |
| `crates/urbudget-services/src/runtime.rs` (01) | `simplefin_import` and `ibkr_apply`/`ibkr_import` read `approval(&p)` and end in the new `save_reviewed` (about 12 lines), plus one test. |
| `ios/UrBudget/Core/BudgetStore.swift` (01) | `Held.service`; the first branch of `approve`; `importService` and `imported` on the repository; `importService` on the store. |
| `android/.../EditReview.kt` (01) | `reviewedImports` and `untilApproved` in `object EditReview`. |
| `android/.../BudgetViewModel.kt` (01) | Two lines in `service()`: `var result` and the `untilApproved` call. |
| `android/.../EditorPreparation.kt` (shared with 03a) | `BankReviewRow.statement`, the `schedule` guard in `decision`, the schedule option and statement line in `prepareBankReview`, `scheduleLinkLabel` and `statementChargeText`. |
| `android/.../ui/BankReview.kt` | One statement `Text` under the refund line. |
| `android/.../ui/SmsAnalysisReview.kt`, `SmsAnalysis.kt` (04, with 03a's picker) | Editor block, Change chip and `labelled(…, category)`. |
| `android/.../res/values/strings.xml` | Five keys in the `<!-- Brief 04 -->` block. |
| `ios/UrBudget/Screens/Accounts/Holdings.swift` | One line: the person's **Update** uses `importService`. |
| `desktop/src/bridge.ts` (shared) | Type fields only (section 3). |
| `crates/urbudget-core/src/sms_import.rs` (04) | `review_item` clears `statement_charge` and `schedule_link`. |
| Tests | `desktop/src/useBudget.test.tsx`, `ios/UrBudgetTests/EngineEditTests.swift` (`EditReviewStoreTests`), `android/.../EditReviewTest.kt`: one test each. |

`bank_import.rs` now calls 05's `loan_writes::repair_charge`, `loan_timeline::REVIEW_DAYS`, `loan_writes::linked_schedules`, `schedules::{read, next}` and 03a's `subcategories::{set_pair, child_of, keep_valid}`. None of those files changed apart from `loan_charges.rs`.

## 5. Checks

| Check | Result | Evidence |
| --- | --- | --- |
| A17 | **passed** (engine and Android unit tests); visual check unexecuted (lead) | Engine: `an_explicit_rules_child_fills_only_an_added_rows_empty_line`. An added file row (the same `bank_import::apply` SimpleFIN and IBKR use) gets Food › Coffee from the explicit rule. A match keeps the entered parent-only label. An archived child gives the parent. Manual entry fills the pair, keeps a chosen category, and adds nothing with `keepCategory`. SMS (wave 2) plus the picker: `aTextsEditorKeepsItsPickedSubcategoryForTheCategoryItsSavedWith` covers confirm, another child, clear, and a category change dropping the pick. |
| A18 | **passed** (engine and client unit tests) | `tests/bank_files.rs` `a_banks_own_categories_give_no_category_and_no_subcategory` (Danske, Boursorama). Refund agreed, mixed or archived, and the matched label kept: wave 2's tests plus `refund_child` from saved purchases only (`e9bd6445`). |
| A31 | **passed** for the picker part (Android unit tests); device run unexecuted | Restore, sort, regroup and partial submit were passed in wave 2. Now passed: the picker-driven manual choice, kept for its category (`aTextsEditorKeepsItsPickedSubcategory…`, `smsEditorPick`). **Unexecuted:** the full saved-review scenario on a device (changed rule, same-name undo, split, skip, duplicate and match together). The lead runs visual and device checks. |
| X05 | **passed** (engine) | `x05_a_part_payment_matched_from_a_file_and_seen_again_leaves_300_due_and_one_charge` (values in section 2). `an_imported_payment_days_before_next_months_installment_is_asked_about_and_charged_only_when_answered` covers the seven-day review and whole-batch charges. `a_lenders_interest_row_is_used_as_the_statement_for_its_installment_in_either_order` covers `useStatement`, either order, unclear cases, declined, and stale. `an_unentered_schedule_occurrence_is_linked_only_when_the_person_confirms_it` covers schedule link confirmation. "Weak match waits": the second source waits as `previouslyMatched`. The "SMS review" leg is modeled as a second source through `bank_import::review`, as bank texts use it; an SMS-specific X05 run is unexecuted. |
| B03 (remaining) | **passed** (unit); visual unexecuted (lead) | The schedule link is never the default: engine `suggested(&row) == new`; desktop "offers a row as a schedule's unentered occurrence only for the person to choose"; iPhone and Android `aScheduleOccurrenceIsOfferedButNeverChosenForThePerson`. F05 at import save: `a_statement_replacing_a_reconciled_estimate_is_saved_only_with_the_reviews_approval`, services `a_bank_connection_import_needing_approval_returns_its_review_and_saves_with_its_key`, desktop "an import saved through transform asks first, then saves with the review's key", iPhone `testABankConnectionImportNeedingApprovalIsReviewedFirst`, Android `anImportNeedingApprovalIsSentAgainOnlyWithItsReviewsKey`. |
| X16 (remaining) | **passed** (unit) | Statement and schedule offers are made per row and only when exactly one row fits. Two rows for one installment, or two rows for one occurrence, offer nothing (tests above). Both are checked again at apply against the budget as it is, so a stale offer can't apply. Bank texts, reviewed one at a time, never carry them (`a_texts_row_never_offers_a_schedules_occurrence`). |
| F05 in imports | **passed** (unit, all clients) | See the B03 row. |

## 6. Tests run

| Suite | Command | Result |
| --- | --- | --- |
| Rust core and services | from `crates/`: `CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 cargo test --locked -p urbudget-core -p urbudget-services --no-fail-fast` at `19553248` | core lib 928 passed, 1 failed (expected `i18n::tests::every_message_in_the_code_is_translated…`), 2 ignored; core integration 57 passed, 1 ignored; services 333 passed; services integration 16 passed. Total 1,334 passed. After `cce82622`: `cargo test -p urbudget-core --test sms_analysis --test sms_import`, 34 passed; `cargo test -p urbudget-core --lib`, 928 passed, 1 failed (the same expected i18n test), 2 ignored. |
| Desktop | from `desktop/`: `npx tsc --noEmit -p tsconfig.json`; `npx vitest run` | tsc clean; 1,358 passed, 13 failed (expected: `src/i18n/catalog.test.ts`, 13 languages; the four new keys below are among the missing) |
| Tauri | `cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml` | exit 0; one pre-existing warning (`StoreInstallStatus` never constructed) |
| Android JVM | from `android/`: `gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` (with the schedule option, before `cce82622`) | 696 run, 695 passed, 1 failed (expected `StringResourcesTest.everyStringIsTranslated`; it lists the five new keys below) |
| iOS | `xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination id=<own iPhone 17 simulator> -derivedDataPath build/dd … test`, with the iPhone changes as committed in `914b1ca8` | 495 executed, 0 failures |

New untranslated keys:
- **Desktop:** "The lender's charge for the installment due {date}", "replaces the estimate of {amount}", "Add as the scheduled {payee} due {date}", "Add as the scheduled transaction due {date}".
- **Android:** `sms_label_change_spoken`, `bank_statement_charge`, `bank_statement_charge_replaces`, `bank_option_schedule`, `bank_option_schedule_plain`.
- **iPhone (Swift source):** the two statement sentences and the two schedule options. `*.xcstrings` were not committed.
- **Rust:** none new. 01's "Review it again", "Review every imported row before saving." and "Invalid date" are reused.

Details are in `inventory/04.md` (Wave 3).

## 7. UI references

| Surface | Reference (`ui-references.md`) | Reused | New |
| --- | --- | --- | --- |
| Desktop import review | §10 `BankImport.tsx:ImportReview`, `ui/Combobox.tsx` | The statement note is the refund note's `<small className="refund-note">` with a `Landmark` icon. The schedule option is a combobox option after "Add as a new transaction". | None |
| iPhone import review | §10 `BankReview.swift:BankReviewItem` | The statement line is a footnote `Label` in `urAccent`, like the refund line. The schedule option is in the row's chooser. | None |
| Android import review | §10 `ui/BankReview.kt:BankReviewItem` | The statement line is body-small, `ur.accent`, semibold, like the refund line. The schedule option is in the chooser. | None |
| Android bank text row and editor | §11 `ui/SmsAnalysisReview.kt:SmsTransactionRow`; §4 `TransactionDialog` | The **Change** chip is a clickable `TagChip` in accent, like **No subcategory**. The editor reuses 03a's `SubcategoryReviewPicker` in `extraFields`. | None |
| F05 review | 01's review sheet and dialog on each client | Shown unchanged for service imports. | None |

Only existing tokens are used. Nothing has a fixed width, and new text wraps within the existing line limits (three lines for the statement on the phones). For RTL, the text sits in the existing direction-aware rows and the amounts go through the masking formatters. The lead runs the visual checks: light/dark, narrow/wide, large text and RTL captures.

## 8. Outstanding work and dependencies

1. **Visual and device checks (lead).** These are B03, A17 and A31 on devices, the Change chip and editor picker on Android, the schedule option on all three clients, and the statement line.
2. **06 surfaces.** The imports leave 05's `NextInstallment`, `UnknownCharge` and `OpenOccurrence` reviews for the loan screens (06) to show and answer. The imports themselves only raise them.
3. **Statements needing a person's split.** A lender's row on a loan with fees or escrow and no estimate to read the parts from offers nothing, and the row stays an unknown charge. Splitting it is 06's charge-repair screen.
4. **Bank texts.** No statement or schedule offers (by design here). If wanted, sms decisions would need a `schedule` action.
5. **Transfer-side question (wave 2 defect 3).** Left to the sync/storage agent, as instructed.
6. **iPhone background IBKR apply.** It never prompts. A change needing approval waits for the person's **Update**.

## 9. Defects found

1. **05's classifier (fixed here, `5929e27f`).** A lender's interest row on the loan account wasn't recognised as a charge, so payments beside it could be estimated twice.
2. **Possible stale loop for bank texts (avoided, `cce82622`).** Bank texts are reviewed one at a time but applied together. Had they carried file-wide statement or schedule offers, two texts for one installment could have been refused as stale on every try. Those offers are now cleared on text rows.
3. **None open** in other agents' areas from this pass.
