# 04 · Imports, reviews and refund offers · wave 2 report

## 1. Branch and commits

Branch `worktree-agent-a62ff25d97ae5e2c1`, worktree `.claude/worktrees/agent-a62ff25d97ae5e2c1`. It is based on the integration commit `a34aead3`, and `b7d12107` (05 wave 2 with 01's sync merge) is merged in, as the lead asked. Nothing was pushed or merged anywhere else.

| Commit | Summary |
| --- | --- |
| `2fdc503d` | Each bank row's suggested action backed by merchant evidence; `legId` on candidates; reviewed SMS children in the engine; payees-only `assistant/sms.rs` (Requests 44, 35) |
| `5d417011` | Desktop import review takes the engine's suggestion for each row (Request 44) |
| `30affc46` | iPhone import review takes the engine's suggestion for each row (Request 44) |
| `1dba411d` | Merge of `b7d12107` |
| `36d04a2d` | Planned loan charges estimated only for payments an import adds (Requests 36, 44) |
| `b7ab0906` | Android reviews take the engine's suggestion; bank texts show and send their subcategory (Requests 44, 35) |
| `8a428f1c` | Test: a transfer conversion chosen in an import is reviewed for reconciled changes on save (Request 44) |
| `c82a0446` | Bank texts offer No subcategory beside a shown one; text inventory (Request 35) |
| `30238d72` | Test: each day offset's suggestion through the compact review and its applied action (Request 44) |
| `35846a75` | A bank text added without its stale subcategory is marked in its local result (Request 35) |
| this commit | This report |

## 2. Delivered

**Engine (all clients, through their existing bridges)**
- **B03 suggestions.** Every bank row, from a file, SimpleFIN, IBKR, the assistant or a bank text, now carries `suggestedAction`, `suggestedMatchId` and `matchReason`. They come from section 8.1's order:
  - known → skip; possible duplicate → review; no candidates → new;
  - a transfer offer → match when sure, review otherwise;
  - only previously matched candidates → review;
  - exactly one unused candidate within three days with merchant evidence → match;
  - anything else → review, with the reason why: ambiguous, near amount, structural, no merchant evidence or date gap.
- **Merchant evidence.** Evidence is one of:
  - the same wording as the payee or its `importedPayee`;
  - a payee rule that renames the wording to that payee (a rename elsewhere, or two rules that disagree, is no evidence);
  - a saved schedule occurrence that the wording names uniquely;
  - for transfer sides and split legs, the other account named or seen before (`transferImportedPayee` on the receiving side).

  A transaction-ID alias is never treated as a merchant.
- **Confidence per row.** Confidence stays on the row in both the full and the compact review, so one shared pool never makes two merchants alike. Two rows that suggest the same candidate are both sent to review (`sharedCandidate`).
- **Suggestions checked again at apply.** A client sends a row's suggestion back unchanged only while the user left the choice to the review. Apply recomputes every suggestion that was taken. One that no longer holds fails with 01's "The budget or this change is different from what you reviewed. Review it again." Explicit choices clear the hint and are applied as before.
- **Split legs.** Candidates carry the saved leg's `legId` (`candidateDetails[].legId`). A leg with an identity keeps its choice when lines are reordered. A legacy `splitIndex` is valid only within its reviewed revision, so a reorder refuses a stale positional choice.
- **Refunds (A18).** A refund takes its purchases' subcategory only when every candidate purchase has the same active child, the person saw it, and it still holds at apply. It is never set beside a category the row already had. A match keeps the label of the purchase it matches.
- **Loans (lead's rule from 05).** `bank_import::apply` passes `loan_writes::generate_for_new` only the IDs of transfers to a planned loan that this import added. A row that is matched, skipped or saved before is never passed, so a second import of the same identity can't bring back an estimate the person deleted. Nothing is estimated in two cases:
  - a file of the loan account itself;
  - a payment whose loan already has an unexplained lender's row within 31 days. The timeline shows that as `missingCharge` instead, so a component a bank entry covers is never estimated again.
- **Reviewed SMS.**
  - The preview wraps each item with the payee rule's child for the reviewed category (`suggestion`).
  - Decisions take `suggested` and `reviewedSubcategory` (rule, manual or none).
  - A stale child is saved as the parent alone and never as another child. A missing parent still fails atomically.
  - Strict analysis and learning stay parent-only.
- **`assistant/sms.rs`.** The SMS payee lookup keeps its own payees-only schema and refuses any other argument at dispatch. Its answer is stripped of labels.

**Desktop** (`BankImport.tsx`: the file import, SimpleFIN, IBKR and assistant reviews all use it)
- The default for each row is the engine's suggestion, never a match on amount alone. Rows without one fall back to the old rules.
- A waiting row's "What to do" value says why it waits.
- The suggested match is listed first and says what backs it.
- A choice made when the review said something else of the row is asked for again.
- The hint is sent only with an untouched choice.
- A refund names its subcategory.

**iPhone** (`BankReview.swift`: bank file, bank connections, IBKR and assistant reviews)
- The engine's suggestion is the default.
- A line under a waiting row says why.
- A line under a suggested match says what backs it.
- The hint is cleared on explicit choices.
- A refund names its subcategory.

**Android**
- The same review behavior in `EditorPreparation.kt` and `ui/BankReview.kt`, for file, SimpleFIN, IBKR and bank text reviews.
- Bank texts (`SmsAnalysisReview.kt`, `SmsAnalysis.kt`, `BankTexts.kt`):
  - Each row shows the subcategory it is added with ("Food & Drinks › Coffee" with a "From rule" chip) and offers **No subcategory**.
  - Choices are kept apart from the analysis (`SmsBatch.labels`). Each is bound to the row's texts and reviewed category, so it survives restore, sorting, regrouping and a partial submit (`only`).
  - Decisions carry `suggested` and `reviewedSubcategory`.
  - A child that went stale before the add is marked `subcategoryFallback` in the text's local outcome.
  - The assistant's path sends neither field.

## 3. Contracts published

**Rust, `crates/urbudget-core/src/bank_import.rs`**
- `Row` has `suggested_action: String`, `suggested_match_id: Option<String>` and `match_reason: String`. On the wire they are `suggestedAction` (`skip|new|review|match`, or `""` for a choice the user made), `suggestedMatchId` and `matchReason`.
- `pub mod reason`: `known`, `possibleDuplicate`, `noCandidates`, `sameMerchant`, `payeeRule`, `scheduled`, `sameTransfer`, `transferSure`, `transferSuggested`, `previouslyMatched`, `ambiguous`, `sharedCandidate`, `nearAmount`, `structural`, `noMerchantEvidence`, `dateGap`.
- `Candidate.leg_id` (`candidateDetails[].legId`). `RefundOf.subcategory_id` (`refundOf.subcategoryId`).
- `pub fn review_worded(b, account, Vec<(BankTransaction, Option<String>)>)` reviews rows with their raw bank wording, as SMS uses it.
- **Hint rule at apply:** send `suggestedAction` back unchanged only for a choice left to the review. Clear it (`""`) for any explicit choice. A taken hint that no longer holds is refused with the 01 key above. A row that has become `known` is skipped silently, as before.
- **Loan rule:** an import passes only the payment IDs it added to `loan_writes::generate_for_new` (`loan_payments_added`).

**Rust, `crates/urbudget-core/src/sms_import.rs`**
- `Review.suggestion: Option<RuleLabel>` (`{ruleId, categoryId, subcategoryId}`) and `pub fn rule_label(b, item)`.
- `Decision.suggested: bool` and `Decision.reviewed_subcategory: Option<ReviewedSubcategory>`. On the wire: `reviewedSubcategory: {source: "rule"|"manual"|"none", ruleId?, categoryId, subcategoryId?}` with `deny_unknown_fields`.
- A malformed `reviewedSubcategory` fails with 03a's "Invalid subcategory data.".

**Rust, `crates/urbudget-services/src/assistant/sms.rs`**
- `payee_history_spec()` (payees-only, `additionalProperties: false`), `payees_only(&args)`, `without_labels(output)`.
- 08 can widen the general tool without touching SMS.

**Desktop**
- `bridge.ts`: `BankRow.suggestedAction`, `suggestedMatchId`, `matchReason`, `candidateDetails[].legId`; type `MatchReason`; `RefundOf.subcategoryId`.
- `BankImport.tsx`: exported `defaultChoice(row)`; `ReviewChoices.evidence` (what the review said of a row when it was chosen).

**iPhone**
- `BankReview.defaultChoice(duplicate:possibleDuplicate:candidates:suggestedAction:suggestedMatch:)`, `BankReview.waiting(_:possibleDuplicate:)`, `BankReview.because(_:)`.
- `BankReviewRow.reason` and `.suggested`.
- `BankStatementText.refund(_:categories:currency:subcategories:)`.

**Android**
- `defaultBankChoice(duplicate, possibleDuplicate, candidates, suggestedAction, suggestedMatch)`, `bankWaitingText`, `bankSuggestedBecause`, `BankReviewRow.reason` and `.suggested`, `refundText(…, subcategories)`.
- For 03a's picker:
  - `SmsSubcategoryPick` (`Untouched` / `ParentOnly` / `Child(id)`) is the picker callback contract.
  - `SmsBatch.labelled(item, pick)` stores an answer; `SmsBatch.label(item)` reads it back.
  - `SmsRowActions.pick` is wired to `labelled`.
  - `SmsShownLabel` and `smsShownLabel(item, batch, suggestion)` give what a row shows and sends.
- `smsReviewed(budget, batch, resolved)` returns rows and suggestions; `smsDecisions(adding, suggested, label)`; `smsOwnChoice`; `smsMarkFallbacks`.

## 4. Shared-file edits

| File (owner) | Hunk |
| --- | --- |
| `crates/urbudget-core/src/investments.rs` (shared) | In `import`, one line carries the client's `suggestedAction` and `suggestedMatchId` onto the row found again, so IBKR follows the hint rule. |
| `crates/urbudget-services/src/assistant/proposals.rs` (08) | In `Change::Deposits`, `row.suggested_action.clear()`: an assistant pick is explicit. |
| `desktop/src/bridge.ts` (shared) | Type fields only (section 3). |
| `android/.../EditorPreparation.kt` (shared with 03a) | Only the bank-review functions: `BankReviewRow` fields, `defaultBankChoice`, `bankWaitingText`, `bankSuggestedBecause`, the `initial` and `refund` lines in `prepareBankReview`, and one hint line in `bankReviewChoices`. |
| `android/.../res/values/strings.xml` | A `<!-- Brief 04 -->` block at the end (13 keys). |
| `crates/urbudget-core/tests/sms_analysis.rs` | Three `Decision` constructors gain the two new fields. |

`bank_import.rs` now calls `loan_records::read_loans`, `loan_charges::is_charge` and `loan_writes::generate_for_new` (05's API). Those files are unchanged.

## 5. Checks

| Check | Result | Evidence |
| --- | --- | --- |
| B03 | **passed** (engine and client unit tests); visual check unexecuted (lead) | See the list under the table. |
| X16 | **passed** (engine and client unit tests); "review an SMS copy" passed in the engine | See the list under the table. |
| A17 | **partially passed** | **Passed:** rule suggestion shown in the SMS review (Android row chip; engine `suggestion`); exactly the reviewed valid choice saved, stale → parent alone, omitted → plain (`sms_analysis.rs`: `a_rules_child_shows_in_the_review_and_only_the_reviewed_choice_is_saved`, `a_child_gone_stale_since_the_review_saves_the_parent_alone_and_never_another_child`, `only_a_whole_purchase_to_add_under_the_rules_own_category_gets_a_suggestion`); a match keeps its label (`a_match_keeps_the_label_the_purchase_already_has`); explicit clear (Android **No subcategory**, `aRowsSubcategory…`). **Unexecuted:** choosing another child through the UI (needs 03a's picker); file, SimpleFIN and manual entry filling eligible gaps from an explicit rule (needs 03b's evidence). |
| A18 | **partially passed** | **Passed:** `a_refund_takes_its_purchases_child_only_when_they_all_have_the_same_active_one` (agreed, mixed, plain, archived, changed since, claimed, ruled) and `a_match_keeps_the_label_the_purchase_already_has`; refund child text on desktop, iPhone and Android tests. **Unexecuted:** a dedicated Danske/Boursorama bank-category file. The import has no path that infers a child from a bank's category, but no test proves it with those formats. |
| A31 | **partially passed** | **Passed:** restore, sort (indices kept), regroup (found by texts), partial submit (`only`), explicit clear and manual choice kept, category change invalidates (`aRowsSubcategoryIsTheRulesUntilChosenAndTheChoiceStaysWithItsTextsAndCategory`); stale or archived child never fails the batch or becomes another child, missing parent fails (`sms_analysis.rs` tests above); late fallback marked (`subcategoryFallback`); assistant-only add sends no label. **Unexecuted:** changed rule, same-name undo, split, skip, duplicate and match together in one saved review on a device; the picker-driven manual choice (03a). |
| X05 | **partially passed** | See the list under the table. |
| Lead's loan rule | **passed** | `a_loan_payment_an_import_adds_is_charged_once_and_never_again_by_a_second_import` (above). |

**B03 evidence**
- `bank_import` tests:
  - `an_unrelated_purchase_of_the_same_amount_ten_days_later_waits_for_a_choice`. This is the 210/120 example: 300.00 opening, 90.00 bill on 1 Dec, 90.00 at Corner Market on 11 Dec waits (`dateGap`). Match leaves 210.00/210.00; Add leaves 120.00 balance and 210.00 cleared. Importing again skips it as known, with no second debit.
  - `a_match_is_suggested_only_within_three_days_and_with_the_merchant_said`. Days 0, 1, 3, 4, 10 and 11, for the same merchant, another merchant, a rule rename and a cryptic text. The default is checked in the full and compact reviews, and the final applied action is checked too.
  - `rules_that_rename_the_wording_elsewhere_or_disagree_are_no_evidence`
  - `two_possible_matches_a_used_one_or_a_near_amount_wait_for_a_choice`
  - `a_suggestion_taken_from_an_older_review_is_refused_once_it_has_changed`
  - `an_entered_occurrence_is_suggested_by_its_schedules_confirmed_wording_unless_another_row_could_be_it`
  - `a_transfer_already_entered_is_suggested_from_either_side_when_the_text_names_the_other_account`
- Clients:
  - Desktop: `matches one unused account side only when the engine has evidence for it…`
  - iPhone: `testDefaultsFollowTheDesktop`, `testASingleCleanMatchIsImportedAndClearedByDefault`, and `testAnUnrelatedPurchaseOfTheSameAmountWaits…`, which goes through the real engine.
  - Android: `defaultsFollowTheDesktop`, `aSingleCleanMatchIsImportedAndClearedByDefault`. These are the updated single-candidate assertions on both phones.

**X16 evidence**
- `rows_sharing_a_pool_are_judged_each_on_its_own_and_never_both_given_one_transaction`: one compact pool for both rows, confidence per row.
- `a_leg_with_a_saved_identity_keeps_its_choice_when_the_lines_are_reordered`: a retained leg resolves by `legId`; a stale positional match is refused.
- Engine `a_texts_own_words_say_which_purchase_it_is_and_two_texts_never_take_one`.
- Desktop `judges two same-day rows sharing one pool…` and `keeps a choice while the review says the same of its row…`: a stale choice can't apply.
- iPhone `testSharedCandidatePoolsAreReadFromTheirSet`; Android `rowsSharingAPoolAreEachJudgedOnTheirOwn…`.
- The existing 2,000-row pool test still shows no expanded mobile pool.

**X05 evidence**
- **Passed:** `a_loan_payment_an_import_adds_is_charged_once_and_never_again_by_a_second_import`:
  - an imported planned payment gets one interest charge ($11,610.00 owed);
  - with that estimate deleted, the same file again is skipped as known and adds nothing;
  - another source's copy matched to the payment adds nothing;
  - a loan account's own file and a payment beside a lender's row estimate nothing.
- **Passed:** `a_transfer_conversion_chosen_in_an_import_is_reviewed_for_reconciled_changes_on_save`. The store's F05 review runs on the import's commit. Here it finds nothing, because the reconciled side keeps its amount, date and status; a step that changes it is refused with `CONFIRM_RECONCILED`.
- **Unexecuted:** the full scenario (a $350 schedule, $150 paid, then matched by file and reviewed by SMS, $300 still due). It needs coverage and cost reconciliation on the whole batch from 05, schedule-link confirmation and the seven-day installment review. See section 8.

## 6. Tests run

| Suite | Command | Result |
| --- | --- | --- |
| Rust core, services, Android crate | from `crates/`: `CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 cargo test --locked -p urbudget-core -p urbudget-services -p urbudget-android --no-fail-fast` | core lib 868 passed, 1 failed (expected i18n), 2 ignored; core integration 56 passed; services 337 passed; Android crate 52 passed, 1 ignored. A later test-only change to `bank_import` was rerun: `cargo test -p urbudget-core --lib bank_import`, 47 passed. |
| Desktop | from `desktop/`: `npx tsc --noEmit -p tsconfig.json`; `npx vitest run` | tsc clean; 1,298 passed, 13 failed (expected: `src/i18n/catalog.test.ts`, 13 languages) |
| Tauri | `cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml` | exit 0; one pre-existing warning (`StoreInstallStatus` never constructed) |
| Android JVM | from `android/`: `gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` | 671 run, 670 passed, 1 failed (expected: `StringResourcesTest.everyStringIsTranslated`) |
| iOS | `xcodebuild … -derivedDataPath build/dd test` on a new iPhone 17 simulator | 473 executed, 0 failures. Run at `36d04a2d`; later commits change only Android, Rust tests and docs. |

New untranslated keys:
- Desktop: "Same amount, another payee — choose", "Same amount, days apart — choose", "Several could match — choose", "Another row may be the same — choose", "Matched to another bank row — choose", "Amounts differ a little — choose", "Matching makes it a transfer — choose", "Suggested: same payee", "Suggested: your payee rule", "Suggested: scheduled transaction", "Suggested: same transfer".
- Android: `bank_wait_other_payee`, `bank_wait_days_apart`, `bank_wait_several`, `bank_wait_shared`, `bank_wait_matched_before`, `bank_wait_near_amount`, `bank_wait_structural`, `bank_suggested_same_payee`, `bank_suggested_rule`, `bank_suggested_scheduled`, `bank_suggested_transfer`, `sms_label_from_rule`, `sms_label_none`.
- Rust: none new (two existing untranslated keys reused).

The iPhone's new English is in Swift. `*.xcstrings` were not committed. Details are in `inventory/04.md`.

## 7. UI references

| Surface | Reference | Reused | New |
| --- | --- | --- | --- |
| Desktop import review | `BankImport.tsx:ImportReview`, `ui/Combobox.tsx` (section 10) | The row's "What to do" combobox: reasons are option labels, and "Suggested: …" is the option description beside "Previously imported" and the memo | None |
| iPhone import review | `BankReview.swift:BankReviewItem` | The footnote line in warning color for waiting rows, as before; a `Label` footnote in secondary color for the suggested match | None |
| Android import review | `ui/BankReview.kt:BankReviewItem` | The existing waiting line (`AnimatedVisibility`, warning color); a muted body-small line for the suggested match | None |
| Android bank text row | `ui/SmsAnalysisReview.kt:SmsTransactionRow` (section 11) | The category `TagChip` shows "Parent › Child"; "From rule" is a plain `TagChip`; **No subcategory** is a clickable `TagChip` in accent color, like "Show message" | None |

Light/dark and contrast use existing tokens only (`ur.warning`, `ur.muted`, `ur.accent`, `Color.secondary`, `.import-review`). Nothing has a fixed width, and new text wraps within existing line limits for large text. For RTL, Android child names pass through `Money.own`; desktop and iPhone text sits in existing direction-aware rows. New text holds no figures, so no masking was needed. Refund amounts already go through `money()` and `Money.format`, which mask. Visual checks (light/dark, narrow/wide, large text, RTL captures) are for the lead.

## 8. Outstanding work and dependencies

1. **03a picker (Android SMS).** The picker and its **Change** action are not shipped, as instructed. Wire 03a's picker to `SmsRowActions.pick` / `SmsBatch.labelled`, on the row and in `TransactionDialog.extraFields`. The callback already takes `Untouched`, `ParentOnly` and `Child(id)`. Restoring a rule's suggestion after **No subcategory** also needs the picker's `Untouched`.
2. **03b rule and refund evidence (item 3)** is not merged on this branch, so it isn't done:
   - apply 03b's explicit rule and refund evidence with 03a's resolver to additions from file, SimpleFIN and manual entry (the A17 eligible-gap fill);
   - define refund evidence from the authoritative purchase set.

   Already in place: existing pairs on matches are preserved, and refund children are limited to agreed active children.
3. **X05 and loan coverage** (05's API is on this branch; the rest waits for 05 and the lead):
   - coverage and cost reconciliation on the whole batch before writing;
   - confirming unentered schedule links separately from matches;
   - the seven-day cross-month installment review after payment evidence;
   - statement imports calling `loanRepairCharge useStatement` with `replaces`. Today a lender's statement row only blocks a new estimate.
4. **F05 approval in import flows (01 wave 2 clients).** The engine asks for approval on any import commit that changes a reconciled entry. Each client's import flow still needs to show 01's review and resend with the approval.
5. **Visual checks** of every surface in section 7 (lead).

## 9. Defects found

- 05's report says generation already covered "imports … for the rows they add". In code, no import path called it before `36d04a2d`: `bankApply`, SimpleFIN, IBKR and bank texts all go through `bank_import::apply`. They do now, with the new-IDs-only rule.
- `loan_charges::classify` doesn't see a lender's interest row imported into a loan account (plain payee, no `loanCharge`) as a charge. Without the guard in `loan_payments_added`, a later checking import would estimate the same interest again. For 05: consider classifying or flagging such rows.
- F05 by design doesn't ask when an import turns a reconciled, uncategorized entry into a transfer side. Its amount, date and status stay, and the account's balance with them. Noted for 01 in case the plan expects it to ask.
