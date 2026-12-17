# 03b · Rules, reimbursements, replacement and conversion · wave 2 report

Request 35, and Request 42 for the corrected payee default. The engine is authoritative throughout. Every client sends actions and reads; no client edits payee rules, payee defaults, reimbursements or category deletion records directly any more.

## 1. Branch and commits

Branch `worktree-agent-a79472187a46dfbc9`, worktree `/Users/ahmedhoranieh/Documents/projects/urbudget/.claude/worktrees/agent-a79472187a46dfbc9`, base `a34aead3`. Not pushed. No other branch was merged.

| Commit | What |
| --- | --- |
| `59884f66` | Payee rules and defaults keep whole pairs, with a shared preview (Requests 35 and 42). New `payee_rules.rs` and its tests; `workflows.rs` delegates rule application; new actions `savePayeeRule`, `deletePayeeRule`; `payeeRulePreview` read. |
| `d802f55f` | Money back follows the expense's subcategories, with a preview and a line limit (Request 35). `reimburse.rs` allocation, `reimbursementPreview`, `confirmedPreviewKey`, codes; `reimburse/detail_tests.rs`. |
| `319d59ef` | Replacing a category can keep it as a subcategory, through one checked action (Request 35). New `category_replace.rs` and its tests; `deleteCategory` moves there; `categoryReplacementPreview`. |
| `ffe0c8b7` | Payee settings on desktop save through the engine, pairs and counts included (Requests 35 and 42). |
| `5c0b9be1` | Desktop money back asks before reducing detail and again after a stale confirmation (Request 35). |
| `f19ee8a0` | Desktop deletes categories through the engine and can keep one as a subcategory; setup too; `budgetEdits.deleteCategory` retired (Request 35). |
| `63da38ed` | Desktop delete dialog waits on the shared placeholder (Request 35). |
| `f2d22ef5` | Android payees, money back and category delete go through the engine (Requests 35 and 42). |
| `88cb1b8b` | iPhone payees, money back and category delete go through the engine (Requests 35 and 42). |
| `9476fca4` | The command table test knows the three 03b reads (Request 35). |

## 2. Delivered by platform

### Engine (`crates/urbudget-core`)

- **`payee_rules.rs`** (new): one logic for payee defaults and rules.
  - A pair (`categoryId` with an optional `subcategoryId`) is read, written and merged whole.
  - `winning_pair` decides the source per line. A rule with a category gives its pair. An invalid child keeps the parent and never falls back to another source. Without a rule category, the saved default applies.
  - `run`/`fill` fill only an empty, eligible line. A categorized line is never filled, by learning or by reapply.
  - `apply_new` handles new transactions and honours the transient `keepCategory: true` hint. A deliberate clear keeps its category empty. Rules may still rename. The hint is stripped and never stored, also on edits.
  - `reapply(b, only)` returns what changed, and the apply uses the same run.
  - `payeeRulePreview {rule?, ruleIds?}` → `{count, renamed, filled, transactionIds, previewKey}`. It runs the same `reapply` on a copy. The key is a SHA-256 over the request, the rules and each changed line before and after.
  - `reapplyPayeeRules` and `savePayeeRule {rule, apply, confirmedPreviewKey}` refuse a moved budget with `STALE_PREVIEW:`.
  - `savePayeeRule` merges by id, keeping unknown fields and the rule's position. It checks match, category and duplicates.
  - A new category without its own child drops the old child. A whole-record echo (the phones) with a new parent and the old child is also dropped.
  - `deletePayeeRule`. `savePayee` keeps the default pair whole, with `__rta` taking no child, and merges as before.
- **`reimburse.rs`**:
  - Money back follows the expense's own lines by (parent, child), including plain lines in order of first appearance.
  - Prior linked returns are deducted per pair. Each category's share is split by largest remainder with stable ties, and the rest goes to the parent's plain line.
  - The deposit identity is kept, and split metadata travels on carved lines.
  - Above 100 lines, the engine retries with one plain line per category and needs consent (`CONFIRM_REDUCED_DETAIL:`). If even that is over 100, it refuses with the specific count.
  - `reimbursementPreview` reads `{allocations, lineCount, fullLineCount, reducedDetail, previewKey}`. `Request.confirmedPreviewKey` is optional. A mismatch returns `STALE_PREVIEW:` and nothing is written.
- **`category_replace.rs`** (new): `deleteCategory` and `categoryReplacementPreview` are one action.
  - **Usage.** Counts transactions, lines, labels, lines kept plain, schedules, payee defaults, rules, assignments with money, loans and subcategories.
  - **Deleting without `replacement`.** Allowed only for an unused category (setup), otherwise refused.
  - **`keepAsSubcategory {mode create|reuse|restore, id, name?}`.** Converts the category in the same edit.
  - **Loans.** A funded payoff plan needs `loans: move|unlink`, plus `relinkTarget` or `confirmSharedLoans` when needed. Loan payment transfers are never relabelled.
  - **The preview.** Returns before/after `Figures` per month: Ready to Assign, the replacement, overspending, and reserved for card payments. It also returns `sameAsPlain` (keeping a label never changes money) and a key over the request, the patch and the months. Stale → `STALE_PREVIEW:`.
  - **Assignments.** Merged as before (`workflows::merge_assignments`, extracted).
- **Reads registered** in `commands.rs`: `payeeRulePreview`, `reimbursementPreview`, `categoryReplacementPreview`. **Tauri** commands are `payee_rule_preview`, `reimbursement_preview` and `category_replacement_preview`.

### Desktop

- **Payees & rules** (`PayeesPage.tsx`, `useLearnPayee.ts`, new `ChildSelect.tsx`). Defaults, bank names, rules and deletes go through `savePayee` / `savePayeeRule` / `deletePayeeRule`. Each has a subcategory select, and an unavailable saved child says "Needs updating…". Counts come from `api.payeeRulePreview`, and Apply sends `confirmedPreviewKey`. The learned-rule toast does the same.
- **Reimburse** (`Reimburse.tsx`). Answers `CONFIRM_REDUCED_DETAIL` and `STALE_PREVIEW` itself:
  - It reads the engine preview and shows each category's share (masked amounts).
  - It asks "Confirm and record {amount}", and after a stale result shows a fresh preview with its own message.
  - No code reaches the screen (`engineCodes.ts`, `errorText`), and nothing is retried.
- **Delete category** (new `CategoryReplacement.tsx`, replacing `BudgetPage.tsx:DeleteCategory`). Shows the usage sentence, a destination picker, "Keep {name} as a subcategory of {category}" (new name, reuse or restore), the loan section, and the latest affected month before and after. The delete carries the preview's key and asks again after a stale result.
- **Setup's "leave it out"** goes through `deleteCategory` without a replacement. Its "in use" now also counts payee defaults, rules, loans and subcategories (A14). `budgetEdits.deleteCategory` is gone.

### iPhone

- **Payees** (`PayeesView.swift`, `BankNames.swift`, `PlanningMath.swift`). The Swift `PayeeRulePreview.changes` mirror is replaced by the engine read `PayeeRulePreview.read` (count, ids, key). Saves, deletes, bank names and the learned-rule toast go through the engine actions. Apply carries the key. `ChildChoice` picks the subcategory, and rule lists show "Parent › Child".
- **Reimburse** (`ReimburseSheet.swift`). A "Less detail" section lists the shares, and the button becomes "Confirm and record". A stale result reads afresh and asks again. Any change to the request clears the consent.
- **Delete category** (`CategorySheet.swift:DeleteCategoryView`). Shows the engine preview, keep option, loan section, before/after figures (`AmountText`) and the stale re-read.

### Android

- **Payees** (`PayeeScreen.kt`, `PayeeIndex.kt`). The Kotlin rule mirror `PayeeRules.changes` is removed; only `normalize` remains, for SMS. Counts come from `vm.read("payeeRulePreview")` with its key. `vm.saveRule` sends `savePayeeRule` (apply with the key), and deletion goes through `deletePayeeRule`. `ChildChoice` handles the subcategory.
- **Reimburse** (`Reimburse.kt`). Same consent and stale flow (`reimburse-reduced` section; "Confirm and record").
- **Delete category**: new `ui/CategoryReplacement.kt` (`DeleteCategorySheet`, with pure `replacementRequest` / `deleteAction`). `BudgetSheets.kt:CategoryEditor` now delegates its "delete" section.
- **`EngineCodes.kt`**. `BudgetViewModel` records `operationFailureCode` and shows the message without the code. A coded refusal is never put up for Retry. `BudgetEditGuard` guards `savePayeeRule` (the rule alone; the whole budget when it applies) and `deletePayeeRule`.

## 3. Contracts published

All are in `crates/urbudget-core/src/payee_rules.rs` unless named otherwise, each documented where it is defined.

- **For 03a (editors and provenance)**
  - `pub fn saved_default<'a>(b: &'a Budget, name: &str) -> Option<&'a Value>`: the saved payee record whose default counts (first non-transfer, non-deleted with that name).
  - `pub fn active_child<'a>(index: &'a Index, parent: &str, child: Option<&str>, eligible: impl FnOnce() -> bool) -> (Option<&'a str>, bool)`: the shared resolver. Returns the child if it is valid and not archived, and whether a configured child was unavailable. `payee_choice::active_child` now calls it.
  - `pub fn winning_pair(b, index, lines, t, rule, default) -> Option<(Origin, Pair)>`, with `Origin::{Rule{rule_id}, Default{payee}}` and `Pair{category_id, subcategory_id, child_unavailable}`: the saved-default result and its provenance.
  - `pub const KEEP_CATEGORY = "keepCategory"`: a new transaction sent with `keepCategory: true` keeps a deliberately cleared category empty (rules may rename). Editors should send it when their provenance is "manual, no category". Never stored.
  - `PAIR = ["categoryId", "subcategoryId"]`; `UNASSIGNED = "__rta"` (no child).
- **For 04 (imports and SMS)**
  - `pub fn evidence(b: &Budget, text: &str) -> Evidence { normalized, bank_key, rule_id }`: normalized merchant evidence and the winning rule.
  - `pub fn rule_pair(b: &Budget, text: &str, account: &str) -> Option<(String, Pair)>`: the winning rule's configured pair for a line in `account`, never a learned one.
  - `pub fn refund_child(b, account, parent, candidates: &[(&Transaction, &Split)]) -> Option<String>`: the eligible refund detail. A child only when every candidate is under `parent` with the same active child and the refund line can carry it.
- **For 09 ("The usual")**
  - `pub fn usual_child(b, payee, parent, account) -> Option<String>`: the explicit shortcut pair's child (winning rule, else saved default) under exactly `parent`. Re-check it at use.
- **For 01 (sync)**
  - `pub enum PairMerge { Same, Local, Cloud, Review }` and `pub fn merge_pair(base: Option<&Value>, local: &Value, cloud: &Value) -> PairMerge`. A pair one side changed comes from that side. Both changing within one category is automatic (local wins). Different categories go to review.
  - `pub fn take_pair(into, from)` copies a whole pair. `pub fn surviving(payees, name) -> Option<usize>` names the payee whose default survives a merge or dedupe.
- **Engine reads and actions (all clients)**
  - **`payeeRulePreview`.** Request `{rule?, ruleIds?}`; reply `{count, renamed, filled, transactionIds, previewKey}`.
  - **`reapplyPayeeRules` and `savePayeeRule`.** `reapplyPayeeRules {ruleIds?, confirmedPreviewKey?}`. `savePayeeRule {rule, apply?, confirmedPreviewKey?}`, whose key is the preview of `{rule, ruleIds:[rule.id]}`.
  - **`deletePayeeRule` and `savePayee`.** `deletePayeeRule {id}`. `savePayee {from, record}`, where `record.subcategoryId` is part of the pair.
  - **`reimbursementPreview`.** Request: the `reimburse` request. Reply: `{allocations:[{categoryId, subcategoryId?, amount}], lineCount, fullLineCount, reducedDetail, previewKey}`. `reimburse` takes `confirmedPreviewKey?`.
  - **`categoryReplacementPreview`.** Request `{id, replacement?, keepAsSubcategory?, loans?, relinkTarget?, confirmSharedLoans?}`. Reply `{id, name, replacement, usage, used, keepOffered, keepRefusal, sameName:[{id,name,archived}], fundedLoans, replacementTarget: none|loan|other, counts?, months?:[{month, before, after}], sameAsPlain?, previewKey?, error?}`. `deleteCategory` takes the same request plus `confirmedPreviewKey`.
  - **Codes** (message prefixes): `STALE_PREVIEW:` (01's) and `CONFIRM_REDUCED_DETAIL:` (`reimburse::CONFIRM_REDUCED_DETAIL`).

## 4. Shared-file edits

- `crates/urbudget-core/src/lib.rs`: `pub mod payee_rules;` and `pub mod category_replace;` (one line each).
- `crates/urbudget-core/src/workflows.rs` (03a's):
  - `apply_rule`/`fill_category` removed. `apply_payee_rules` calls `payee_rules::apply_new`, and `reapply_payee_rules` calls `payee_rules::reapply`.
  - Action arms: `savePayee` (through `payee_rules::save_payee`), `reapplyPayeeRules` (`reapply_action`), new `savePayeeRule` and `deletePayeeRule`, and `deleteCategory` (`category_replace::delete`).
  - `upsert_transaction_through` strips `keepCategory` on edits.
  - New `pub(crate) fn merge_assignments`, extracted from the old delete arm.
- `crates/urbudget-core/src/payee_choice.rs` (03a2's): `active_child` delegates to `payee_rules::active_child`. An `Index` is built before the saved-default loop.
- `crates/urbudget-core/src/commands.rs` (01's): the three read arms, and the routing test's read list.
- `desktop/src-tauri/src/lib.rs` (01's): three read commands, registered after `reimburse_transaction`.
- `desktop/src/bridge.ts`: `api.reimbursementPreview`, `api.payeeRulePreview` and `api.categoryReplacementPreview`. `desktop/src/format.ts`: `errorText` also strips `STALE_PREVIEW: ` and `CONFIRM_REDUCED_DETAIL: `.
- `desktop/src/Register.tsx` (03a's): one line passing `preview` to `ReimburseForm`.
- `desktop/src/BudgetPage.tsx`: imports `DeleteCategory` from `CategoryReplacement.tsx` and passes `transform`/`done`. The old `DeleteCategory` and the `CategoryPicker`/`deleteCategory` imports are removed.
- `desktop/src/SetupWalkthrough.tsx`: leave-out goes through the engine, and `inUse` is wider. `desktop/src/budgetEdits.ts`: `deleteCategory` removed.
- **Tests adjusted**:
  - `budgetEdits.test.ts`: the two delete tests are replaced by a pointer to the engine tests.
  - `moves.test.ts`: the merge-move test now builds the engine's outcome.
  - `SetupWalkthrough.test.tsx`: mocks the engine delete.
  - `PayeesPage.test.tsx`, `useLearnPayee.test.tsx` and `Reimburse.test.tsx`: mock the reads.
- Android:
  - `BudgetViewModel.kt`: `operationFailureCode`, readable errors, no Retry for coded refusals; `saveRuleAndApply` → `saveRule`, and new `read`.
  - `BudgetEditGuard.kt`: two action mappings.
  - `ui/BudgetSheets.kt`: delete section delegated; its old state removed.
  - `res/values/strings.xml`: the `<!-- Brief 03b -->` block at the end.
- iOS:
  - `PlanningMath.swift`: `PayeeRulePreview` is now an engine read.
  - `UrBudgetTests/PlanningTests.swift`: the mirror's `differences` assertions were removed. The rule preview test now checks the engine's ids, the keyed apply and a stale refusal.
  - No `project.pbxproj`, `project.yml` or `.xcstrings` changes.

## 5. Checks

| Check | Result | Evidence |
| --- | --- | --- |
| A5 | **passed** (engine). Client UI **unexecuted**. | Rust `two_halves_come_back_by_child_and_a_reversal_reopens_one`: two $25 returns on the A4 receipt give $22.50/$2.50 each by child. Reversal (delete) reopens $25. Unlinking a carved deposit keeps its labels and reopens $25. `an_earlier_plain_return_takes_nothing_from_the_children`. iOS `EngineEditTests.testReimbursingRoundTripsThroughTheStore` (undo, Choose/unlink) still passes. Legacy Choose markers and redo were not driven on screens. |
| A6 | **passed** | Rust `ties_go_to_the_first_child_and_category_shares_match_the_legacy_split`: two 1-cent lines and a 1-cent return go to the first child, the second cent to the other. Category totals equal the legacy split. |
| A10 | **partially passed** | Rust `deleting_a_parent_with_children_leaves_no_crossed_pairs`: deleting a parent with children into another category leaves no `sc-` reference anywhere. Money is unchanged and undo restores definitions, lines, rules and schedules. Rule and default pair edits drop a child on a parent change (`saving_a_rule_keeps_the_pair_whole…`, `saving_a_payee_keeps…`). Clear, change parent and hide on transaction lines are 03a's paths, not re-run here. |
| A13 | **passed** on engine, desktop and iPhone. Android **compiled and wired; not executed against the engine.** | Rust `the_preview_counts_and_names_what_the_apply_changes` (rename only, fill only, both, none, single rule and all rules: ids and counts equal). Also `a_rule_fills_its_whole_pair…`, `a_child_that_no_longer_holds…` (archived), `a_category_cleared_on_purpose_stays_cleared…` (manual and explicit clear), and `a_preview_the_budget_moved_past…`. iPhone through the real FFI: `PlanningEngineTests.testRulePreviewsCountWhatReapplyingChanges` (ids, keyed apply, stale) and `SubcategoriesTests.testARulesPairIsSavedAndItsPreviewIsWhatApplyChanges`. Desktop: `PayeesPage.test.tsx` (counts and key wiring with a mocked engine). Android JVM tests cannot load the engine. The guard mapping is tested (`CategoryReplacementTest.ruleActionsGuardTheRuleAloneUnlessTheyApply`). |
| A14 | **passed** (engine, desktop setup); hiding not re-tested | Rust `a_category_used_only_by_plans_or_defaults_is_not_deleted_as_unused`: covers schedule-, subcategory-definition- and default-only use (refused without a replacement; an explicit Unassigned clears every reference in one edit), an empty assignment (deleted as unused) and a loan category without a plan. Hiding is a flag that deletes nothing; it was not re-tested here. Desktop `SetupWalkthrough.test.tsx` "leaves out a budget's categories…" now goes through `deleteCategory` without a replacement, in one undo step. No automatic conversion: `keepAsSubcategory` is only ever sent when the person ticks it. |
| A23 | **passed** (engine, iPhone FFI, desktop UI with mock) | Rust `a_deposit_near_the_line_limit_keeps_detail_reduces_it_or_refuses`: 98 → 100 lines with both children; 99 → preview of 100 lines with one $50 parent share and a required confirmation; 100 → refusal naming 101. Rust `shares_span_lines_and_a_reused_line_takes_the_shares_child` covers spanning, prior plain returns and stale same-parent reuse. iPhone `SubcategoriesTests.testMoneyBackNearTheLineLimitAsksBeforeReducingDetail` covers 98/99 through the FFI. |
| A27 | **passed** (engine); desktop and iPhone flows **passed** with mock / FFI | Rust `replacing_funded_coffee_moves_the_money_the_same_way…`: both replacements give $500 assigned, $460 available and $40 reserved (from $25). Only the conversion creates the Coffee path. A plain destination purchase stays plain. Undo restores. Desktop `CategoryReplacement.test.tsx` (keep, key, figures shown, masked through `money`). iPhone `SubcategoriesTests.testReplacingACategoryCanKeepItAsASubcategory`. |
| A28 | **passed** (engine); sync, cancel and redo **unexecuted** | Rust `conversion_reuses_restores_or_names_and_refuses_what_it_cannot_do`: covers active-name reuse, archive restoration, a different name, a source with children, payment and Unassigned destinations, stale and missing consent with no partial change, and the overflow-safe merge. iPhone FFI covers "a category with subcategories can't become one" and stale. Sync of a conversion and cancel/redo on screens were not driven. |
| A30 | **passed** on engine, desktop and iPhone; Android and Tauri **compiled, not driven** | Rust `a_confirmation_the_budget_moved_past_is_stale`: a 99-line deposit requires `CONFIRM_REDUCED_DETAIL:` without a key. A changed deposit gives `STALE_PREVIEW:`, also through `commands`. Nothing is written, and the fresh key applies with one change. Desktop `Reimburse.test.tsx` "asks before recording with less detail…": the fresh read, no raw code on screen, `record` called once per click with no auto-retry, and the new key. iPhone FFI: both codes arrive intact and `BudgetStore.readable` drops them. Android: `EngineCodes` test; `operationFailureCode` path compiled. Tauri: commands compiled (`cargo check`), and `engineCode` strips Tauri's `Error: ` prefix. One undo step per apply is structural: one engine command. |
| X04 | **passed** (engine); saved-view repair and F05 prompt **unexecuted** (dependencies) | Rust `a_funded_loan_category_needs_a_choice_and_keeps_its_payments_as_paid`: the preview shows the loan disposition and needs `loans`. Move sets the LOAN goal once; unlink stops funding. Replacing the destination's own target needs `relinkTarget`. The loan payment transfer is never relabelled; the reconciled purchase and the rule only get the label. Reserves are counted once (A27 figures). Saved-view repair is 08's existing path, and the F05 reconciled prompt on relabelling is 01's. Neither was re-run here. |
| 04 / 09 consume the same configured pair without a learned child | **passed** (contract level) | Rust `imports_and_shortcuts_get_configured_pairs_only`: `rule_pair`, `evidence`, `refund_child` and `usual_child` return the configured pair, and never the child last used. Use by 04 and 09 is theirs. |

## 6. Tests run

Final runs on the committed tree:

| Area | Command | Result | Baseline |
| --- | --- | --- | --- |
| Rust | `cd crates && CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 cargo test --locked -p urbudget-core -p urbudget-services --no-fail-fast` | 1,217 passed, 1 failed (expected `i18n::tests::every_message_in_the_code_is_translated…`, now also listing the 03b keys), 2 ignored | 1,196 |
| Tauri | `CARGO_INCREMENTAL=0 cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml` | exit 0; one pre-existing warning (`StoreInstallStatus`, `src/updates.rs`) | n/a |
| Desktop types | `cd desktop && npx tsc --noEmit -p tsconfig.json` | exit 0 | n/a |
| Desktop | `cd desktop && npx vitest run` | 1,297 passed, 13 failed (expected `src/i18n/catalog.test.ts`, one per language) | 1,294 |
| Android | `cd android && JAVA_HOME=/opt/homebrew/opt/openjdk@21 … bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` | 671 run, 670 passed, 1 failed (expected `StringResourcesTest.everyStringIsTranslated`) | 667 run |
| iOS | `xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination id=<UrBudget-03b> -derivedDataPath build/dd CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- test` | 474 passed, 0 failed (`** TEST SUCCEEDED **`) | 471 |

- **New tests.**
  - Rust: 21 (`payee_rules/tests.rs` 9, `reimburse/detail_tests.rs` 7, `category_replace/tests.rs` 5).
  - Desktop: 5 (`CategoryReplacement.test.tsx` 3, `Reimburse.test.tsx` 1, `PayeesPage.test.tsx` 1). The 2 delete tests in `budgetEdits.test.ts` were removed with the function they tested.
  - Android: 4 (`ui/CategoryReplacementTest.kt`). `PayeeIndexTest.ruleChangesMirrorTheEngineRules` became `bankTextIsNormalizedAsTheRulesReadIt` because the mirror it tested is gone.
  - iOS: 3 in `SubcategoriesTests`. `PayeePlanningTests` lost its `differences` assertions, whose helper is gone; `PlanningEngineTests.testRulePreviewsCountWhatReapplyingChanges` gained the engine checks.
- **Expected-failure keys added.**
  - Rust: 20 English keys (inventory).
  - Desktop: 31 new `t`/`tn` keys.
  - Android: 33 new `strings.xml` names (strings and plurals) in the 03b block.
- **First iOS run.** One new test failed on my own fixture: Dining Out had a subcategory, and the engine rightly refused to convert it. The test now removes it and also asserts that refusal.

## 7. UI references

Consulted `ui-references.md` sections 7 (category deletion), 8 (payee settings and rule editor) and 9 (reimbursement sheet). Each surface keeps its existing container and components:

- **Desktop:** `Modal`, `CategoryPicker`, `.field` selects, `data-table`, `Placeholder`.
- **iPhone:** `CompactForm` sections, `Picker`, `Toggle`, `AmountText`.
- **Android:** `UrSheet`, `SheetHeader`, `Choice`, `SwitchRow`, `CheckRow`, `ListCard`/`ListRow`, `Notice`.

No new visual component types; no screenshots were taken (no GUI driving in this brief).

## 8. Outstanding work and dependencies

- **03a editors: send `keepCategory: true`.** The desktop, iOS and Android transaction editors should send it on a new transaction whose category was cleared on purpose (provenance manual, no category). Until then, a rule can still fill such a line on save. The engine side and its test are done.
- **03a: child pickers in the transaction editors** should resolve through `payee_rules::active_child`. Their projection already uses it via `payee_choice`.
- **04 / 09** consume `evidence`, `rule_pair` and `refund_child` / `usual_child`. Only the engine contracts exist.
- **01 sync merge** should apply `merge_pair` / `take_pair` / `surviving` to payees and payee rules. The functions and tests are here; the merge itself is not wired.
- **Desktop `bankNames.ts`** still has `reapplied` / `ruleChanges`, used only by its own tests (the app uses the engine). Remove them, with their tests, in a cleanup pass.
- **Android:** `category_delete_confirm_required` is now unused. It is left because translated catalogs carry it; remove it with the Gemini pass.
- **Visual and device checks for the lead:**
  - payee and rule subcategory pickers on all three clients;
  - the reduced-detail consent on desktop, iPhone and Android (99 free lines);
  - the replacement dialog with keep, loan and stale paths;
  - setup leave-out with a category used only by a default;
  - Arabic and long-language layouts of the new texts;
  - masked amounts in the figures and shares.
- **Not executed:**
  - A28 sync of a conversion and cancel/redo on screens;
  - A30 on a running Tauri app and an Android device;
  - X04 saved-view repair (08) and the F05 prompt (01);
  - A5 Choose markers and redo on screens.

## 9. Defects found elsewhere

- **Before this brief, the clients deleted a category by editing records directly** (`budgetEdits.deleteCategory` on desktop, including setup). That path left subcategory references, payee default and rule children, and loan payoff targets inconsistent. Setup's "unused" test also ignored payee defaults, rules, loans and subcategories. Both are now fixed through the engine.
- **The phones' rule previews were their own mirrors** (`PayeeRulePreview.changes` in Swift, `PayeeRules.changes` in Kotlin). They differed from the engine on some lines, such as placeholders and saved defaults, so a count could differ from what Apply changed. They are replaced by the engine read.
- **Android showed engine error codes raw.** `BudgetViewModel` put `error.message` on screen as is, so a coded refusal (`STALE_PREVIEW:`, or 01's `CONFLICT:` when it isn't caught first) would show its code. It now strips the two 03b-relevant codes. Other codes (01's `CONFIRM_UPGRADE:`, if Android ever receives one) are left to 01.
- **Pre-existing:** Swift 6 actor-isolation warnings in widget and app files during iOS builds, and the Tauri `StoreInstallStatus` warning. Untouched.
