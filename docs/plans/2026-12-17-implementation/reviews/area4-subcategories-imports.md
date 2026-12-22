# Review, area 4: subcategories, imports, transaction editing and rule application

Independent review of `c742a0d7` (baseline `a58384ea`). The reviewer did not write this code. Findings
are proven by the failing tests in `crates/urbudget-core/tests/review_area4.rs`, committed with this
file. No product code was changed.

## Scope covered

**Plan and briefs:** plan sections 1 to 3.7 (3.2 boundaries and "Where checks run", 3.3, 3.4, 3.6),
6, 8.1 (import paragraphs), and 11 (A1 to A36, X01 to X23); `03-transaction-entry.md`,
`03b-rules-and-reimbursements.md`, `04-imports.md`, `review-decisions.md`, `agent-rules.md` and
`tracker.md`. Reports: `03a-part1-wave1`, `03a2-wave1`, `03a-wave2`, `03b-wave2`, `04-wave2`,
`04-wave3` and `03-wave3`.

**Engine (`crates/urbudget-core/src`), read at `c742a0d7`:**
- In full: `subcategories.rs`, `split_identity.rs`, `payee_rules.rs`, `payee_choice.rs`,
  `category_replace.rs` and `sync_merge/labels.rs`.
- In part: `bank_import.rs` (`filed`, `Matches`, `target_matches`, `Evidence::suggest`,
  `reviewed`, `new_transaction`, `took_suggestion`, `suggestions_now`, `apply`, refunds,
  `link_occurrence`, `loan_payments_added`); `sms_import.rs` (`ReviewedSubcategory`,
  `apply_batch`, `apply`); `workflows.rs` (`apply`, `bulk_category`, `duplicate`,
  `upsert_transaction_through`, `payee_rule`); `commands.rs` (`apply`, `apply_steps`);
  `store.rs` (`commit_inner`, `commit_edit`, `save_checked`/`save_reviewed`); `reimburse.rs`
  (`left`, `divide`, `detail`, `line`, `mark`); `investments.rs` (`import`,
  `invested_accounts`, the `filed` test).
- Diffs only: `schedules.rs`, `import_sync.rs` and `spending/breakdown.rs` (how reports resolve
  lines).

**Services:** `simplefin.rs` (`simplefin_import`), `ibkr.rs` (`ibkr_import`), `runtime.rs`
(`simplefin_import`, `ibkr_apply`/`ibkr_import`, `save_reviewed`) and `lib.rs` (`Database::change`).
From the assistant: the `proposals.rs` diff (`reparted`, `restate`, `ScheduleOp`, `add_rules`,
`Change::Add`, the bank-import pick), the `sms.rs` diff, and the head of `tools/labels.rs`.

**Desktop:** `src-tauri/src/lib.rs` (`import_bank_file`, `upsert_transaction`, `account_update`);
`forms.tsx` (lines, `addLine`, `removeLine`, `submit`); `TransactionRow.tsx` (`build`, `choose`,
split, `removeLine`); `categories.ts` (`subcategoryIndex`, `childToSave`, `lineCategoryName`);
`payeeChoice.ts` (`keepingCleared`); and `BankImport.tsx` (refund label).

**Android:** `TransactionsScreen.kt` (`TransactionDialog`'s state and save, `firstSplit`,
`survivingLine`, `singleLine`, `splitLine`); `PayeeIndex.kt` (`PayeeChoices`, `SplitIdentity`);
`SmsAnalysis.kt` (`SmsBatch.label`/`labelled`); `ui/SmsAnalysisReview.kt` (`confirm`,
`smsShownLabel`, `smsEditorPick`, the editor's review picker); and `BankTexts.kt`
(`smsMarkFallbacks`).

**iPhone:** `Core/Subcategories.swift` (`childToSave`, `resolve`); `TransactionEditor.swift` and
`ScheduleEditor.swift` (their save paths); `TransactionsList.swift` (`bulkTakesChild`, bulk
category); `PayeeIndex.swift` (`clearedOnPurpose`); and `BudgetStore.saveTransaction`.

**Commits whose changes were read through the files above:** `6ad63527`, `542327f1`, `a34aead3`,
`3344c018`, `59884f66`, `319d59ef`, `2fdc503d`, `f19ee8a0`, `36d04a2d`, `e0ce64f1`,
`13468853`, `e9bd6445`, `db955420`, `cce82622`, `7e3cf2a3`, `0d9571c6` and `c742a0d7`.

## Method

1. Read the plan rules for each check in scope.
2. Traced every write path that sets, carries or drops a `subcategoryId`, `legId` or bank
   identity: the editors on each platform, bulk, duplicate, split and collapse, payee rules and
   defaults, bank files, SimpleFIN, IBKR, bank texts, assistant proposals, schedules, category
   replacement, sync labels and the YNAB refresh.
3. Checked for each path whether it reaches `subcategories::settle` (`Mode::Save`) or only a
   store check (`Mode::Check` or `Mode::Draft`). Those modes refuse bad new picks, but they keep a
   carried child that no longer holds.
4. Wrote Rust integration tests for each suspected defect. Synthetic data only.

The tests were run with
`CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 cargo test --locked -p urbudget-core --test review_area4`.
All three fail at the asserted plan rule, as expected, and every assertion before them passes. No
client tests were run. No simulator, emulator, browser pane or desktop app was driven.

## Findings

| ID | Severity | Area | File:line | Scenario | Rule | Evidence | Suggested owner |
| --- | --- | --- | --- | --- | --- | --- | --- |
| F1 | minor | Imports: transfer conversion | `crates/urbudget-core/src/bank_import.rs:1884` (ordinary match with an explicit target), `:1891`–`1900` (`filed`). The callers that skip `subcategories::settle`: `desktop/src-tauri/src/lib.rs:653`, `crates/urbudget-services/src/simplefin.rs:911`, `ibkr.rs:739` → `investments.rs:1559`, `assistant/proposals.rs:1092` | A purchase filed as Investing › Roth in a budget account is joined to the broker's row (IBKR, or a SimpleFIN or file row naming the broker). It becomes a transfer across the budget's edge to an investment account, which can't carry a child (`Lines::eligible_at`). `bank_import::apply` keeps `subcategoryId`. Only the phones' `bankApply` (`commands.rs:196`, settled at `:250`) clears it. Desktop file import, SimpleFIN and IBKR on every platform, and assistant imports store it: the desktop's `Mode::Draft` and the services' `save_reviewed` accept a carried child that no longer holds (`subcategories.rs:678`–`681`, `validate_write` at `:812`). The same file therefore saves differently on a phone and on the desktop. The entry reads as Investing's own, the editor shows "Subcategory unavailable" on a line the person never mislabelled, and the hidden child comes back if the transfer is later turned back into a purchase. No money changes. | Plan 3.6, "Bank files and sync": "Converting an expense to a broker transfer in `filed` removes ineligible detail." Plan 3.2, "Where checks run", item 5: apply the same rules to `bank_import::apply`. | `review_area4.rs`: `matching_a_purchase_to_a_broker_transfer_drops_its_subcategory_on_every_path` fails at line 77 (`left: Some("sc-roth")`) after the `bankApply` assertion passes. `joining_a_filed_purchase_to_the_brokers_row_drops_its_subcategory` fails at line 101 (`left: Some("sc-roth")`). | 04 (imports): clear the child where `bank_import::apply` converts a line, or settle in `bank_import::apply` itself so every caller gets it. Lead to confirm. |
| F2 | minor (needs a decision; money placement) | Payee rules vs. a manual choice | `crates/urbudget-core/src/payee_rules.rs:148`–`153` (`empty`). Editors: `desktop/src/payeeChoice.ts:123`, `ios/UrBudget/Core/PayeeIndex.swift:173`, `PayeeIndex.kt` `clearedOnPurpose` | The person adds money in, from a payee a rule files under Shopping, and picks Ready to Assign by hand. Every editor then writes `unassigned: true`. On save, `upsert_transaction` runs the rules, and `empty` treats a fresh inflow with no category as a gap, whatever the explicit mark says. `explicitly_unassigned` is read for money out only. The editors never send `keepCategory` for Unassigned (03 wave 3 contract). The income is saved under Shopping instead of Ready to Assign, which moves money from Ready to Assign into Shopping. Money out picked the same way is kept. This is inherited from main's `fill_category`. | Plan 3.6, "Manual choice": "An explicitly selected parent, child or Unassigned wins." The same table's "New or reapplied rule" row says to keep today's criteria for fresh inflows, so the two rows disagree for money in. | `review_area4.rs`: `money_in_left_to_unassigned_by_hand_is_not_filled_by_a_rule` fails at line 130 (`left: Some("shop")`). The money-out assertion before it passes. | Lead decides which row governs. If "Manual choice" does, 03b reads the `unassigned` mark for inflows in `empty` (or the editors send `keepCategory` for Unassigned). |

No critical or major defects were found in this area.

## Checked and found correct

- **Resolver and write checks (A10, A36, plan 3.2):**
  - `decide` keeps an unchanged pair, keeps a carried child only where it holds, refuses unknown,
    other-parent, ineligible and newly archived picks, and authorizes archived copies only from
    the template or the repaid expense.
  - `settle` clears in `Mode::Save` only.
  - `check_patch` returns early for patches that touch no choice.
  - `check_definitions` refuses parent changes and deletes of children in use.
- **Editors on all three platforms (B01, B04, A16):**
  - A category change drops the old child (`SplitIdentity.kept`, desktop `childToSave`, iOS
    `childToSave`).
  - A suggestion's child is written only while it's active.
  - Split starts from the original object on the first line and clean ones after (desktop
    `addLine`, Android `firstSplit`).
  - Collapse keeps the actual survivor (desktop `removeLine`, Android `survivingLine`).
  - Saves go through `upsert_transaction` (desktop) or `saveTransaction` (phones), so the result
    is settled.
- **Split identity:**
  - `forget`, `copy_line`, `rebuild` (a second continuation starts clean without a child),
    `keep_unique` on every upsert, and `check_loan_lines`.
  - `schedules::occurrence` drops `legId`, `loanAllocations`, `loanCharge` and bank IDs, then
    runs `keep_valid`.
  - `workflows::duplicate` runs `forget` and `keep_active`.
  - Proposals' `reparted` uses `rebuild`, and `restate` keeps a same-parent child only.
- **Payee rules and defaults (A13, A29):**
  - `fill` touches only single, empty or placeholder lines in budget accounts.
  - A rule's stale category doesn't fall back to the default.
  - `updated_pair` drops the old child on a parent move, including a whole-record echo.
  - `check_child` admits only active children of the parent.
  - `plan`/`preview` and `check_key` bind the request, the rules and the changed lines, so the
    preview and the apply count from the same run.
  - Sync `pair` sends different parents to one review, and `lines` never lets a relabel land
    under a moved parent.
  - `saved_default`'s exact-name lookup that skips nothing is main's behaviour, kept on purpose.
- **Bank matching (B03, X16):**
  - A suggestion needs at most 3 days, the exact amount, and merchant evidence (generic wording
    and equal-length conflicting renames give none).
  - Two rows claiming one candidate, or a schedule match another row could be, go to review.
  - A taken suggestion is worked out again at apply.
  - `used` refuses two rows matching one transaction.
  - An older preview can't consume a previously matched side.
  - A split leg's key includes its `legId` (or place) and content, so a relabel or reorder makes
    the choice stale.
- **Loans (X05, engine side):**
  - `loan_payments_added` charges only payments this import added, never matched ones.
  - Imports into the loan's own account estimate nothing.
  - SMS adds reach the same code through `bank_import::apply`.
- **Refunds (A18):**
  - A refund's child comes only from saved purchases that agree, read again at apply.
  - It is filled only into an empty line, never beside a prefilled category.
  - The desktop review shows the path it will save.
- **Bank texts (A17, A31, engine and Android):**
  - `ReviewedSubcategory::check` and `child` check the source shape, then that the child is
    active and eligible on the saved line, and that a rule's child is still that rule's.
  - A stale choice saves the parent alone.
  - Android sends only the shown label, binds a choice to its texts and category, and marks
    fallbacks by bank ID.
  - The assistant's SMS reading gets payees only, without children.
- **Schedules (A8, A20):**
  - Occurrences keep a template's archived child and drop one that no longer holds.
  - `link_occurrence` fills the template's pair only into an empty line.
  - Proposals strip children from new schedules and run `restate` on category changes.
- **Category replacement (A14, X04 engine side):**
  - Unused-only delete without a replacement.
  - Keep-as-subcategory only between ordinary categories, with a preview key.
  - `carries` excludes loan payments and lines that can't carry detail.
  - The deleted category's children are cleared everywhere, payee and rule references
    included.
  - The result is settled and validated.
- **Bulk categorize (plan 3.3):**
  - The whole selection is validated before writing.
  - Transfers and splits are refused.
  - A child needs an eligible budget-side line.
  - Parent-only clears the child.
  - The iPhone offers children only when every selected entry can take one.
- **Reports:** spending and drilldowns resolve lines through `line_child` with eligibility, so a
  stale child (such as F1's) never counts under a child.
- **YNAB refresh (`import_sync`):** labels are taken off before the merge and put back on the same
  line ID under the same parent. A parent changed in YNAB drops the label.

## Not checked

- Client UI behaviour on screens: A5, A7, A12, A13, A16 (label-only dirty state, retry,
  resizing), A21, A28, A30 and A31's reopen, sort and remap on a device, and X04/X05 end to end.
  The brief forbids driving simulators, emulators and the desktop app.
- Client unit tests were not run (Swift, Kotlin, TypeScript). Of the existing Rust tests, none
  were run: only the three in `review_area4.rs`.
- iOS `BankReview.swift`, Android `BankReview.kt`, desktop `Register.tsx` bulk wiring and
  `EditorPreparation.kt` were not read line by line.
- Only the head of `assistant/tools/labels.rs` was read: the read tools' scopes, not their write
  paths. `subcategory_proposals.rs` was not read.
- `reimburse.rs`'s `carve`, `plan`/`preview` key and the 100-line fallback were not traced past
  `detail`.
- `sync_merge`'s grouping of payee and rule fields into one `[categoryId, subcategoryId]` unit
  was taken from `labels::settles`, not traced in `sync_merge.rs`.

## Notes for the lead (not findings)

- **Other places a carried child is kept.** F1's pattern applies wherever a desktop or services
  action changes a line's eligibility through `db.change` without `settle`.
  - The one seen: `account_update` (`desktop/src-tauri/src/lib.rs:399`). Changing a tracking
    account's type into or out of the invested set (`investment`, `retirement`, `otherAsset`)
    keeps children on the transfers to it. The phones' `accountUpdate` settles and clears them.
  - It's the same rule, and it was not made a separate finding.
- **Rule children on bank file and SimpleFIN rows.** A bank file or SimpleFIN row shows only
  `Row.category_id`. On save, an explicit rule's child is added too (`new_transaction` →
  `apply_payee_rules`), so the review shows "Food" and saves "Food › Coffee".
  - The plan requires a visible suggestion only for bank texts ("Saving never appends an unseen
    rule label"). Files and SimpleFIN may "fill an explicit pair", so this is within the plan as
    written.
  - Consider whether the file review should show the path, as the bank-text review does.
- **Archived children within one transaction.** `decide`'s "unchanged" test is per transaction,
  not per line. A child already on one line of a transaction, archived since, is accepted on a
  new line of the same transaction.
  - No shipped editor offers archived children, and `rebuild` strips the second continuation,
    so this was not reachable from the paths read.
