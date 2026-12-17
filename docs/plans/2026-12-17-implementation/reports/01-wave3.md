# Brief 01 · wave 3 report: storage, sync and protection, integration pass

Agent: implementation agent for brief 01, wave 3 (Requests 35, 36, 38, 39 and 50). Base: integration commit `bad50ec6`. QA tooling's `35506086` was merged in at the lead's request, for the X13 fix and the merge timings.

## 1. Branch and commits

- Branch `worktree-agent-ae2bda7e419bbd9c5`, worktree `.claude/worktrees/agent-ae2bda7e419bbd9c5`.
- Commits, oldest first:
  - `794e6b80` Sync merge: payee pairs through 03b's contract, due-period coverage review, X13 race keeps both payments.
  - `e216d3e6` An edit's totals are seen on the request's day (07's defect), engine and runtime.
  - `e4eb97d3` Subcategories of a category YNAB deleted are one repair choice (L09).
  - `2bccaac8` Tests: F05 on transfer conversion; A28 through the merge, cancel, Undo and Redo.
  - `3c5897df` Merge `35506086` (QA tooling).
  - `dc76235d` Sync merge speed: the same results with less work.
  - `76976508` `runtime.rs` imports `engine` only in its tests (a warning left by `e216d3e6`).
  - `2b09d624` Android: an edit's totals are seen on today's day.
  - `9061601c` Android: Later says “Not saved” with Try again; Redo after a protected Undo is reviewed (X18).
  - `6a1be13f` iOS: an edit's totals are seen on today's day.
  - `e8fd1c42` iOS test: Redo after a protected Undo is its own review (X18).
  - `c1d1639d` Test: A28's conversion through protocol 1's merge.
  - `c09f87e8` Test: a period coverage answer keeps the cloud's version once in Backups.
  - The commit with this report and the `inventory/01.md` rows comes after these.

## 2. Delivered

**1. Payees and payee rules in sync merge (A29).**
- `sync_merge/labels.rs::pair` now goes through 03b's `payee_rules::merge_pair` and `take_pair`.
  - The result is always one side's whole pair: a category with its own child, never Dining › Bakery.
  - When both sides keep the same parent, the child still follows the step-4 label rule (A11).
- `dedupe_payees` uses 03b's `surviving`.
  - Same-name additions are grouped by trimmed, lowercase name, local payees first.
  - The survivor is kept whole and the rest of its group is dropped.
  - `surviving` matches names exactly, so the group's names are normalized to the group key before it is called.

**2. 07's defect: totals after an edit ignored the day.**
- `store::edit_totals(b, month, as_of, day)` calculates on the day, with `calculate_in` and the day's context, when one is given.
- `Store::edit_steps_on(…, day)` is new, and `edit_steps` calls it without a day.
- Kept totals are reused only for the same day. That covers the edit cache and a status tap's fast path, `status_change_on`.
- The runtime's `edit_budget` and its patch Undo and Redo read an optional `asOfDate`.
- iOS (`BudgetStore`) and Android (`BudgetRepository`, `SqliteBudgetStorage`) now send today's date.
  - Reviews still bind to the month.
  - Each client keys its kept figures by the day.
- The desktop needed no change. It calculates totals itself through `calculate_budget` with `asOfDate`.

**3. Coverage conflicts for one loan due period (2a's limits; X03, A35).**
- New `sync_merge/periods.rs`, run after the occurrence coverage. It treats these as one reviewed choice per loan and due date:
  - a waiver or opening credit on one device against a payment on the other;
  - two waivers;
  - payments through two different schedules.
- A conflict needs all of these:
  - both sides added claims for that due date;
  - what the base already settled, plus both sides' claims, is more than the minimum.
- Only the losing side's new claims go: its new transactions, and its new adjustments in `loans[].periodAdjustments`.
- These stay without a question:
  - distinct payments that don't go through two schedules, even beyond the minimum;
  - anything that fits the minimum.
- A payment's claim is the required part its own side's `loan_timeline` credits to that installment.

**X13 (QA tooling's defect, priority).**
- A part payment raced offline against a full posting now keeps both payments, with no question. The full posting can be the schedule's own posting or a full payment entered by hand.
  - Before, `funding::coverage` treated a whole posting plus any partial as over-claimed and dropped the rejected side.
- The occurrence review now asks only when each side recorded all of the occurrence. A full record is either:
  - a posting of it; or
  - an allocation whose `scheduledAmount` is at least the occurrence's amount.
- That case is the same money twice.
- Distinct partials stay, beyond the occurrence too. This matches loan-records “Atomic merge” item 3: permit distinct confirmed partial transfers, and never deduplicate merely by period.
- The period shows as covered, with the rest as credit. The loan's repair list names the race (`CompetingCoverage`, “Both real payments stay; review them together”).
- **The race's charge.** Each device generated the period's charge when it first credited the period. The charge ID is the same on both, but the dates differ. That used to raise a `transaction/loan-charge:…/amount` conflict.
  - Now a `loan-charge:` row that both sides added, both `source: generated`, and that differs only in its date settles to the earlier date.

**4. YNAB refresh (L09).**
- When YNAB deleted a category that has subcategories here, the refresh asks once per category. The path is `Subcategories of category {id}`.
- **`local`** keeps the category here.
  - It is put back after the nearest earlier category this budget still has.
  - Its subcategories and labels come with it.
- **`remote`** deletes the definitions and clears their labels on:
  - transaction lines;
  - schedule template lines;
  - payees and payee rules.
- Answering the category's own `Category {id}` question with `remote` counts as `remote` here too.
- A refresh keeps schema 3.

**5. “Later” the same everywhere (plan section 5).**
- Android now says it.
  - Later, Cancel or **Move to the new sync** at a review shows the message “Not saved. Your change is still here to try again.” with **Try again**.
  - **Try again** sends the declined change once more, and it is reviewed again.
  - The newest declined change replaces an older one. Another budget, or this budget's content replaced, forgets it.
  - Editors keep their drafts as before.
- How each platform behaves now:

| Platform | An edit declined at its review | Undo or Redo declined |
| --- | --- | --- |
| Desktop | The budget goes back to the saved one and the change waits in Redo, to be made and reviewed again. The form that sent it stays open. No message. | Stays where it was in the history. No message. |
| iPhone and iPad | A sheet that sent the change stays open with it and shows “Not saved. Your change is still here to try again.” | Nothing moves. No message. |
| Android | The message with **Try again**, which keeps the change reachable. The editor draft is kept for recovery as before. | The same message with **Try again**, which asks again. |

**6. F05 on transfer conversion (04's open question).**
- Decided from plan section 5 (F05). The rule compares effective postings after transfer conversion, and asks only when a posting that was reconciled on either version changes.
- Turning a reconciled entry into a transfer side keeps its own posting, so on its own it doesn't ask. It does ask when the conversion also changes a reconciled posting in a protected account:
  - the incoming side is created reconciled there;
  - the other side's own reconciled entry is merged away;
  - the entry's amount, date or status changes with the conversion.
- This is a test only; the engine already behaved this way.

**7. Tests left open.**
- X18 Redo after a protected Undo, on both phones.
- A28 through the merge (engine and protocol 1), cancel, Undo and Redo.

**8. Inventory.**
- The wave-1 row now names the F05 setting “Ask before reconciled entries change”.
- The wave 2b `review_not_saved` row now describes Android's message.
- A wave 3 block lists the new English.

**Lead's item 2: sync merge speed.**
- The record merge notes which transactions are new on one side only (`Cx::added`). The occurrence and due-period coverage read only those, and return at once unless both sides added some.
- `loan_records::validate_merge` inspects the two sides only when the result has an issue that isn't a repair.
- The schema floor:
  - isn't read again when the budget is already at the newest schema;
  - otherwise stops at the first record that needs the newer one (`format::required_schema`).
- `restore` reads the used accounts, categories and labels in place.
- `restore_definitions` reads each side's definitions once. It used to copy them for every label that resolves to nothing.

## 3. Contracts published

**Calculation day on edits.**
- `edit_budget`, `undo_budget` and `redo_budget` (runtime) accept an optional `asOfDate`, a `YYYY-MM-DD` date.
- Its month must be `asOfMonth`. Otherwise the call is refused with “Invalid calculation reference month.” and nothing is saved.
- The returned totals are seen on that day.
- Rust: `store::edit_totals(b, month, as_of, day)`, `Store::edit_steps_on(expected, steps, month, as_of, day)`.
- Android: `BudgetStorage.edit`, `undoEdit`, `redoEdit` and `historyEdit` take `asOfMonth`, which may now be a date. Storage sends the month plus `asOfDate`, and its review call sends the month.

**Due-period coverage conflict.**
- Key `period/<loanAccountId>/<dueDate>`.
- Kind `loan`, label = the loan account's name, `about: {"date": due}`, field `coverage`.
- Values `{"type":"loanCoverage","date":due,"entries":[{payee,date,account,amount}]}`. This is the same value type as the occurrence conflicts (`coverage/<schedule>/<date>`), so the existing viewers show it.
- An adjustment's entry has payee “Waived installment” or “Opening credit”, account = the loan's name and a positive amount.
- Answers are `local` or `cloud`.

**Occurrence coverage rule (X13).**
- The occurrence review (`coverage/<schedule>/<date>`) asks only when each side has a full record of the occurrence.
- Part plus full, and partials beyond the occurrence, are all kept.

**Generated charge.**
- One `loan-charge:` row, added on both sides as `generated` and differing only in its date, merges to the earlier date with no question.

**YNAB repair.**
- Path `Subcategories of category {id}`, answers `local` and `remote`.
- Values `{"category", "subcategories": [names], "keep": true|false}`.
- Texts “Keep {category} here, with {names}” and “Delete {category} and {names}”, with the field “subcategories, category deleted in YNAB”.

**Other.**
- `format::required_schema(budget) -> u32` gives the same schema as `required(budget).schema`, stopping at the first record that needs the newer one.
- Android `BudgetViewModel.notSaved: SharedFlow<Long>` and `tryAgain(number)`, backed by `DeclinedChanges` in `EditReview.kt`.

## 4. Shared-file edits

- **Rust core, 01's own:**
  - `sync_merge.rs`, `sync_merge/labels.rs`, `sync_merge/funding.rs`, new `sync_merge/periods.rs`, `sync_merge/feature_tests.rs`;
  - `store.rs`, `format.rs`;
  - `import_sync.rs` (new repair function, a `value_text` arm, a `describe` arm, one test).
- **Rust core, others':**
  - `loan_records.rs`: `validate_merge` only, a 4-line early return.
  - `reconciled.rs`: one test.
  - `category_replace/tests.rs` (03b): two tests and a helper, added at the end.
- **Services:**
  - `runtime.rs`: `edit_budget` and `undo_redo_patch` read `asOfDate`; `totals()` gained a day argument; the `engine` import moved into the tests.
  - `cloud/sync.rs`: tests only.
- **Android:**
  - `BudgetRepository.kt`, `SqliteBudgetStorage.kt`, `BudgetViewModel.kt`, `EditReview.kt`;
  - `ui/App.kt`: one `LaunchedEffect` after the review dialog;
  - `EditReviewTest.kt`.
- **iOS:** `Core/BudgetStore.swift`, `UrBudgetTests/EngineEditTests.swift`.
- **Docs:** `inventory/01.md`.
- **Not edited:**
  - QA tooling's `desktop/src-tauri/tests/performance.rs`: a local hash print was used to compare merge results, then reverted.
  - `web/scripts/sync-v2-checks.mjs`.
  - Any `strings.xml`, `*.xcstrings` or desktop catalog.

## 5. Checks

| Check | Result | Evidence |
| --- | --- | --- |
| X18 (Redo after a protected Undo, phones) | passed (this part) | Android `EditReviewTest.undoIsReviewedAndLaterKeepsBothStacks`: Redo is its own review, Later keeps Redo, approval moves it once and brings Undo back, with each step sent first without a key and then with it. iOS `EditReviewStoreTests.testProtectedChangesAreReviewedFirstAndDeclinedOnesSaveNothing` checks the same on the store. Cross-device `sync-v2-checks` X18 PASS (protocol 2, current builds). Screens: the lead's visual run. |
| A28 (sync, cancel, redo) | passed (engine and protocol 1) | `category_replace::tests::a28_a_conversion_merges_with_the_other_devices_edits_without_assigning_twice`: unrelated edits merge; a new purchase there keeps Coffee with nothing assigned; a competing October plan is one choice, $500 or $505, never doubled. `a28_cancel_changes_nothing_and_undo_and_redo_move_the_whole_conversion`. `cloud::sync::tests::a28_a_conversion_merges_once_with_the_other_devices_edits_on_protocol_1`. Protocol 2 on the local Worker: unexecuted, because `sync-v2-checks` has no A28 scenario. |
| A29 | passed | Engine: `a29_pairs_merge_through_03bs_contract_and_stay_whole`, `a29_same_name_payees_keep_the_one_surviving_picks` and the two earlier A29 tests. Protocol 1: `a29_payee_and_rule_pairs_sync_whole_on_protocol_1`. Cross-device: `sync-v2-checks` A29 PASS. |
| L09 (YNAB part) | passed | `import_sync::tests::subcategories_of_a_category_ynab_deleted_are_one_repair_choice`: nothing is decided before the answer; Keep restores the category in place with its definitions and labels; YNAB deletes them and clears their labels; schema stays 3; answering the category question counts. Each client's display of the choice: unexecuted (lead). |
| X03 (coverage parts) | passed | `x03_a_waiver_against_a_payment_for_one_due_period_is_reviewed` (waiver and opening credit, both answers, both orders; a fitting 150 + 200 and two plain payments stay), `x03_two_schedules_for_one_due_period_are_reviewed`, `x03_two_claims_on_one_occurrence_are_reviewed_and_fitting_partials_stay` (updated for X13), protocol 1 `a_waiver_against_a_payment_is_one_answer_on_protocol_1`. Cross-device: `sync-v2-checks` X03 PASS. |
| A35 (coverage part) | passed | The same protocol-1 test, answered both ways. Keeping this device's waiver keeps the cloud's version, with the payment, once in Backups. Nothing is kept before the answer. The next syncs add no copy and no upload. A restore through the Backups screen and protocol 2: unexecuted. Cross-device: `sync-v2-checks` A35 PASS (label part). |
| X13 (race) | passed | `x13_a_full_posting_raced_against_a_part_payment_keeps_both_payments`: schedule posting and entered payment, both sync orders. No question; both kept; one charge; `inspect` clean; October covered with 500.00 counted; `CompetingCoverage` lists both; converges. Protocol 1: `x13_a_raced_full_posting_and_part_payment_both_stay_on_protocol_1`. Cross-device: `node scripts/sync-v2-checks.mjs --only X13` PASS, both races in state `merged`. Its other parts (350/450 schedules, skip, reversal, Fresh Start) are brief 05's fixtures, not run here. |
| Day totals (07's defect) | passed (engine) | `store::tests::an_edits_totals_are_seen_on_the_requests_day`: the 25th reads overdue; by month it doesn't; the status path on the 25th and then the 5th; a day outside the month is refused with nothing saved. Phone wiring: compiled and the full suites pass; no phone test asserts the sent date. |
| F05 transfer conversion | passed | `reconciled::tests::a_reconciled_entry_turned_into_a_transfer_side_asks_only_when_a_reconciled_posting_changes`. |
| Sync merge speed | measured | Table below. |

**`labeled_budget_performance`, before and after.**
- Same debug test build of `desktop/src-tauri` (dependencies, `urbudget-core` included, at opt-level 3).
- `before` is `3c5897df`; `after` is `dc76235d`. Three alternating runs each.
- Times are the median of the three runs' medians, in ms, with the minimum in brackets. The machine was shared.

| Fixture | Before | After | Ratio |
| --- | --- | --- | --- |
| representative, plain | 14.14 (13.22) | 10.32 (10.26) | 0.73 |
| representative, extended | 16.64 (16.59) | 10.51 (9.81) | 0.63 |
| representative, labeled | 24.94 (24.86) | 12.47 (12.17) | 0.50 |
| long-history, plain | 51.63 (50.82) | 40.66 (38.69) | 0.79 |
| long-history, extended | 57.49 (56.00) | 37.00 (36.83) | 0.64 |
| long-history, labeled | 81.51 (77.82) | 44.85 (43.24) | 0.55 |

- **Labels now cost** about 2 ms (representative) and 8 ms (long-history) over the same content unlabeled. Before, they cost 8 ms and 24 ms.
- **Same results.**
  - 18 merges were hashed in both builds, with timestamps scrubbed and the conflict keys included.
  - Each of the 6 fixtures had three merges: as timed, with a new entry on each side, and with no base.
  - The hashes were identical.
  - These fixtures have no posted loan payments, so the race paths are covered by the unit tests above.
- **Where the time goes now** (representative plain, phases timed with temporary instrumentation, since removed):
  - the record merge, about 4–5 ms (unchanged since the baseline);
  - `domain::validate`, about 3 ms (unchanged);
  - `inspect` of the result, about 0.4–1.4 ms (needed);
  - the floor scan on schema-2 budgets, about 0.8 ms (needed).
- **Before the change**, the same budget also spent:
  - 1.2 ms on occurrence coverage;
  - 2.0 ms on `validate_merge`;
  - 1.4 ms on `restore`;
  - 6.7 ms more in `restore` when labeled.

## 6. Tests run

Rust runs used `CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4`.

| What | Command | Result |
| --- | --- | --- |
| Rust core and services | `cargo test --locked -p urbudget-core -p urbudget-services --no-fail-fast` (crates/) | Core lib: 936 passed, 2 failed, 2 ignored. The failures are the expected `i18n::tests::every_message_in_the_code_is_translated…` and `test_support::invariant::tests::reimbursements_give_each_envelope_the_same_back_with_or_without_children` (section 9; it fails at `35506086` without this branch). Core integration: 56 passed, 1 ignored. Services lib: 336 passed. Services integration: 16 passed. 1,344 passed in all (base 1,325). |
| Protocol-1 tests after the last test change | `cargo test -p urbudget-services --lib -- cloud::sync` | 26 passed |
| Desktop Tauri | `cargo test --locked --manifest-path desktop/src-tauri/Cargo.toml --no-fail-fast` | lib 5; `performance` 1 passed, 3 ignored; `updater_transport` 6 |
| Labeled timings | `performance labeled_budget_performance --ignored --test-threads=1 --nocapture` | passed in every run (before and after binaries) |
| Cross-device checks | `node scripts/sync-v2-checks.mjs` (web/), local Worker on 127.0.0.1, `sync_qa` from this branch | 14 PASS, exit 0. No `--old` builds, so the older-build parts of A15, A19, X02 and X23 were not run. |
| Android | `bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` | 693 run, 1 failed: the expected `StringResourcesTest.everyStringIsTranslated`, with no keys from this wave. `EditReviewTest` 4/4. Base: 692. |
| iOS | `xcodebuild … -destination id=<UrBudget-01w3, iPhone 17, iOS 27.0> -derivedDataPath build/dd … test` | 492 passed, 0 failures. No `*.xcstrings` change. |
| Desktop TypeScript | not run | `desktop/src` wasn't touched. |

**Expected-failure keys this wave adds**, Rust only:
- “Waived installment”
- “Opening credit”
- “Keep {category} here, with {names}”
- “Delete {category} and {names}”
- “subcategories, category deleted in YNAB”

## 7. UI references

- **Android “Not saved” message.**
  - It uses the existing message host (`ui/Toasts.kt`, `ToastAction`), like the import message's “Categorize” offer: one line with its action at the end.
  - It stays 10 s, as an action that isn't Undo does. The same words replace a message already showing.
  - It shows no amounts.
- **Due-period conflict.** The existing sync conflict viewers show it on every client, as a `loanCoverage` value like occurrence coverage (01 wave 2a).
  - Its amounts go through those viewers' existing money formatting, which brief 10's privacy helpers cover. No new amount rendering was added.
  - Lead to check: a waiver row reads “Waived installment”, with the loan's name in the account column.
- **YNAB subcategory repair.** It is shown by each client's existing YNAB refresh review, from the conflict's texts.
- No new screens, so no reference captures were needed.

## 8. Outstanding work and dependencies

- **Translations** (Gemini): the five Rust keys above.
- **Lead's visual checks:**
  - Android's “Not saved” message with Try again (light/dark, RTL, large text, narrow and wide);
  - the due-period conflict on each client;
  - the YNAB subcategory repair choice.
- **“Later” still differs in one place, for the lead to decide:**
  - The desktop says nothing when it keeps the change in Redo.
  - iOS says nothing for a declined Undo or Redo.
  - Android now says it for all three.
- **Protocol 2:**
  - A28 has no `sync-v2-checks` scenario.
  - The older-build runs (`--old`) of the cross-device checks weren't made in this pass.
- **X13's other parts** (350/450 schedules, late extras, skip, reversal, rematch, Fresh Start) are brief 05's.
- **The raced period's credit** shows in the loan's repair list (`CompetingCoverage`). How the payoff screens present it is brief 06's.
- **Merge speed:**
  - What's left is the baseline's own work: the record merge allocates each record's ID several times, plus `domain::validate`.
  - Both could be made cheaper, but neither is a regression.
- **The invariant test failure** in section 9 belongs to QA tooling and 03b.

## 9. Defects found

1. **X13: a race dropped a real payment** (QA tooling's report). Fixed in `794e6b80` (section 2).
2. **A raced period's charge asked a question.** Both devices generate the same `loan-charge:` ID, dated by each one's own first payment, and the date belongs to the loan money unit, so the merge asked about the charge's amount. Fixed: the earlier date wins with no question.
3. **`test_support::invariant::tests::reimbursements_give_each_envelope_the_same_back_with_or_without_children` fails at `35506086` itself**, which already contains `bad50ec6`.
   - The message is “new deposit: definition or child metadata changed ["details/category/food", "details/payee/Market"]”.
   - I checked this in a scratch worktree at `35506086`, since removed.
   - QA tooling's report has it passing on its own base `87f144c1`. This points to its test meeting 03b's money-back-by-subcategory change.
   - Not brief 01's code. Owners: QA tooling and 03b.
4. **Merge speed: `restore_definitions` copied all of each side's definitions for every label that resolves to nothing.**
   - The labeled fixture has 58–103 such labels on purpose.
   - That cost 5–20 ms per merge. Fixed in `dc76235d`.
5. **The protocol-1 test harness doesn't apply `seal_budget` on upload.**
   - So labeled protocol-1 harness tests (A11 and A29 earlier; A28 here) prove the merge that protocol 1 shares with protocol 2, not a real protocol-1 publish.
   - A real protocol-1 account refuses schema 3 (“Move to the new sync”). The test docs say so.
6. **The labeled performance fixture is at schema 2 though it holds labels.**
   - So the merge still scans it for the schema floor. Real labeled budgets are at schema 3 and skip that scan.
   - A note for QA tooling's fixture, not a product defect.
