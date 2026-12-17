# 03a part 1 · Subcategory core · wave 1

Request 35 (subcategories). Engine, shared fixtures and read models on desktop, iOS and Android. No screens.

## 1. Branch and commits

- Branch `worktree-agent-a200000b4dc60b873`, worktree
  `/Users/ahmedhoranieh/Documents/projects/urbudget/.claude/worktrees/agent-a200000b4dc60b873`, based on
  `c133b5f9` (tip of `claude/release-2026-12-integration` when I started).
- `6ad63527` Add subcategory definitions, write checks and split identity to the engine
- `be73b171` Read subcategories on desktop
- `61c1ca98` Read subcategories on Android
- `a3c38a48` Read subcategories on iOS
- This report and `inventory/03a-part1.md` are in the commit after it (“Report brief 03a part 1, wave 1”).

## 2. Delivered

**Engine (`crates/urbudget-core`)**

- `subcategories.rs` reads `Budget.extra.subcategories` (`[{id, categoryId, name, archived?}]`; a missing list
  is empty, a missing or null `archived` is false) and `subcategoryId` on split lines, payees, payee rules and
  schedule template lines. `Index` looks definitions up by ID (unambiguous only) and by parent. Names compare by
  `name_key`: runs of Unicode white space become one space, trimmed, then Rust `to_lowercase`.
- Resolver: `Index::resolve`, `line` and `default` return `Plain`, `Valid(&Definition)` (archived ones
  included) or `Unavailable(Unknown | Ambiguous | OtherParent | Ineligible)`. An unavailable choice counts as the
  parent's own spending and stays in the file.
- Eligibility (`Lines::eligible`): the line has an ordinary category (it exists, is not a card payment category
  and is not a placeholder: `local-uncategorized` or named “Uncategorized”/“Uncategorized Transactions”). With no
  transfer peer (the split's `transferAccountId`, else the transaction's), the account must be on budget. With a
  peer, the two sides must differ in on-budget status and the off-budget side must not be an invested account
  (`investments::invested_accounts`). Starting balances have no category, so they never qualify.
- Structure is checked on every load (`domain::validate` → `check_line`, `validate_lists`): shapes, ID and name
  bounds, at most 5,000 definitions. Whether a reference resolves is never a load error. Merged duplicates
  (two definitions with one ID, two with one name) stay loadable; same-named children get an `ordinal` in stable
  ID order.
- Actions (`workflows::apply`): `createSubcategory {id, categoryId, name}`, `renameSubcategory {id, name}` and
  `setSubcategoryArchived {id, archived}`. Each is one undo step and retry-safe: the client allocates `sc-` plus
  an opaque ID once and resends it, and an identical retry changes nothing. No delete, no reparent.
  - ID checks: the `sc-` prefix with a non-empty suffix, at most 100 bytes, not reserved (`__rta`,
    `__uncategorized`, `__none`, …, anything starting `__`). It must not collide with a category or another
    definition. The reverse direction is checked too: a new category ID equal to a definition ID is refused.
  - Names are 1–200 bytes after trimming. Duplicate names in one parent are refused, archived ones included (the
    archived case says to restore it).
  - The parent must be an ordinary category.
- Category rename, move, hide and group changes leave children alone. Deleting a category with a replacement
  clears children on the moved lines (`settle`), so no line keeps another parent's child.
- Write checks (plan 3.2) in `subcategories::validate_write` / `settle` / `check_patch`. They compare the pairs
  `{category, child}` before and after a write, only for records the write touched:
  - A newly selected pair must be a valid, active child on an eligible line. Archived → “This subcategory is
    archived…”; ineligible → “Only spending from a budget account…”; anything else → “This subcategory isn't
    available here…”.
  - A choice the record already had survives restatement. If the write made it invalid (a new category, a
    transfer, an account move), it is cleared on deliberate saves (`settle`). Picking the same parent without a
    child clears the child.
  - A stale choice that was already unavailable before the write is left alone. Status-only edits never look at
    pairs.
  - Authorized copies may carry archived choices: a schedule occurrence (the template had the pair), a template
    from `schedule_future` (the line had it) and a repayment line (the expense it repays had it).
  - Definitions: an owner change is refused, a removal is refused while anything still uses the definition, and
    renames and new entries are checked as in the actions.
- `bulk` with `operation: "category"` takes an optional `subcategoryId`. It checks every selected entry before
  writing anything and skips entries already set that way. The patch therefore holds only real changes (its
  upsert count is the changed count), and `workflows::bulk_category` returns that count.
- `bulk` `duplicate` drops archived or unavailable children from the copies (`keep_active`) and strips line
  identity with `split_identity::forget`: `id`, `legId`, `bankImportIds`, the reimbursement link and marker,
  `loanAllocations` and `loanCharge`. The existing stripping of `reimburses`/`reimbursementDeposit` stays.
- Schedule posting keeps the template's valid children, archived ones included (`keep_valid`), and drops
  unavailable ones. Occurrence lines no longer copy the template's `legId`, `loanAllocations` or `loanCharge`.
  The provider split `id` stays, because YNAB-imported schedules are read by it.
- `split_identity.rs`:
  - When an editor copies a line's object to its new lines, `upsert_transaction` keeps the identity on the first
    and strips it from the rest (`keep_unique`).
  - `rebuild(original, plan)` keeps the original object on the first continuation and starts new lines clean, so
    a collapse keeps the survivor. A category change on a line clears its child.
  - `new_leg_id` / `ensure_leg_id` allocate `lg-…` IDs on demand and never backfill.
- Fresh Start keeps `subcategories`. Retained lines, templates and payee defaults keep their choices.

**Desktop (`desktop/src`)**: `types.ts` adds the `Subcategory` type, `Budget.subcategories?`, and
`subcategoryId?` on `Split`, `payees[]` and `payeeRules[]`. `categories.ts` adds `subcategoryNameKey` (the
engine's white-space set, written out, then `toLowerCase`) and `subcategoryIndex(budget)`, cached per budget
object. The index offers `list`, `get`, `children`, `canHaveChildren`, `eligible`, `resolve`,
`resolveDefault`, `path`, `ordinal` and `named`. `patch.ts` needed no change: `subcategories` travels as an
extra and lines are whole objects.

**Android (`nativeapp/Subcategories.kt`)**: `Subcategory`, the sealed `SubcategoryResolution`,
`subcategoryNameKey` and `SubcategoryIndex(budget: JSONObject)` with the same functions, plus
`SubcategoryIndex.of(budget)`, cached per budget object. The budget stays JSON, so unknown keys survive
`applyBudgetPatch`.

**iOS (`UrBudget/Core/Subcategories.swift`)**: the same model, `subcategoryNameKey` (by scalar) and
`SubcategoryIndex(budget: JSON)`. The budget stays `JSON`, so unknown keys survive `BudgetPatch`. The fixtures are
test-bundle resources (`project.yml` and `project.pbxproj`).

## 3. Contracts published

| Contract | Where | Notes |
| --- | --- | --- |
| Wire: `extra.subcategories: [{id, categoryId, name, archived?}]` | `subcategories.rs` `KEY`, `Definition` | Unknown keys on a definition are kept (`Definition.extra`) |
| Wire: `subcategoryId` on `Split.extra`, `payees[]`, `payeeRules[]`, `schedules[].transaction.splits[]` | `subcategories::REFERENCE` | Absent = unchanged in partial updates, `null` = clear (`Choice::read`) |
| Actions `createSubcategory`, `renameSubcategory`, `setSubcategoryArchived` | `workflows::run` → `subcategories::{create, rename, set_archived}` | Inputs as above. IDs are client-allocated (`sc-` + `budgets::new_id`) |
| `bulk` `operation: "category"` + optional `subcategoryId` | `workflows::bulk_category(b, ids, action) -> Result<usize>` | All-or-nothing. Unchanged entries are skipped |
| `Index`, `Lines`, `Resolution`, `Unavailable`, `Definition`, `name_key`, `child_of`, `set_pair`, `set_child`, `Choice` | `subcategories.rs` | For 03a part 2, 03b, 05 and 08 |
| `Selector {categoryId, detail: "all"\|"plain"\|"child", subcategoryId?}` + `Selector::matches(index, lines, t, s)` | `subcategories.rs` | For 08's reports, details and CSV. An unresolved child counts as plain |
| Write checks: `Touched::{all, transaction, patch}`, `Before::capture`, `Mode::{Save, Check, Draft}`, `validate_write`, `settle`, `check_patch` | `subcategories.rs` | Already wired: see section 4 |
| Duplicates and occurrences: `keep_active`, `keep_valid` | `subcategories.rs` | 05 should call `keep_valid` from any new posting path |
| `split_identity::{LEG, LEG_PREFIX, LINE_LINKS, forget, copy_line, Line, rebuild, keep_unique, new_leg_id, ensure_leg_id}` | `split_identity.rs` | `ensure_leg_id` is for 05's loan allocations. Never backfill |
| Error messages | `subcategories.rs`, listed in `inventory/03a-part1.md` | 13 new `t!` keys; callers show them as returned |
| Desktop `Subcategory`, `subcategoryIndex`, `subcategoryNameKey`, `SubcategoryResolution` | `desktop/src/types.ts`, `desktop/src/categories.ts` | |
| Android `Subcategory`, `SubcategoryIndex`, `SubcategoryResolution`, `subcategoryNameKey` | `android/.../nativeapp/Subcategories.kt` | |
| iOS `Subcategory`, `SubcategoryIndex`, `SubcategoryResolution`, `subcategoryNameKey` | `ios/UrBudget/Core/Subcategories.swift` | |
| Fixtures | `shared/fixtures/subcategories.json`, `subcategories-expected.json` | Values checked against the engine in Rust tests |

**Handoff to 08:**

- `shared/fixtures/subcategories.json` case `A4` holds `a4-receipt`, a card split of −5000 into Groceries −4500
  and Coffee −500. It also holds `a4-cash` (−1000, plain) and `a4-refund` (card, +500 Groceries).
- `subcategories-expected.json` `cases.A4` has the hand-computed figures:
  - Food activity −5500, available 44500.
  - Spending: groceries 4000, coffee 500, plain 1000.
  - 3 transactions, 4 lines, by account card 4500 and cash 1000.
  - Selector totals, with line IDs written as `"transactionId:lineIndex"`: `{categoryId:"food"}` → 5500; `plain`
    → 1000 (`a4-cash:0`); child `sc-groceries` → 4000 (`a4-receipt:0`, `a4-refund:0`); child `sc-coffee` → 500
    (`a4-receipt:1`).

## 4. Shared-file edits outside my ownership

All small. Each calls into `subcategories.rs` or `split_identity.rs`.

| File (owner) | Change |
| --- | --- |
| `lib.rs` (01) | `pub mod split_identity;` `pub mod subcategories;` |
| `domain.rs` (01) | `valid_id`, `valid_text` → `pub(crate)`. The split loop calls `subcategories::check_line(s)?`, and `validate` calls `subcategories::validate_lists(b)?` before the schedule checks |
| `commands.rs` (01) | `apply`: capture `Before` (except `method == "workflow"`, which checks itself), `settle` before validation. `apply_steps` `Step::Patch`: `Touched::patch` + capture, then `settle` after applying |
| `store.rs` (01) | `commit_edit`: `check_patch(.., Mode::Check)` only when `recover` (user edits). Undo and redo replay history unchecked. `commit_inner` draft arm: `check_patch(.., Mode::Draft)`. `status_change` → `pub(crate)` for the A26 test |
| `workflows.rs` (03a, me) | `apply` wraps `run` with capture and settle. Three new action arms. `bulk_category`. `duplicate` uses `forget` and `keep_active`. `fill_category` uses `set_pair`. `upsert_transaction`: `keep_unique` plus capture and settle |
| `schedules.rs` (05) | `apply` calls `keep_valid` on each occurrence. `occurrence` drops `legId`, `loanAllocations`, `loanCharge` from copied template lines |
| `fresh_start.rs` (01) | `"subcategories"` added to the kept fields |
| `ios/project.yml`, `ios/UrBudget.xcodeproj/project.pbxproj` (lead) | `Subcategories.swift` (app), `SubcategoriesTests.swift` and both fixtures (test bundle), four pbxproj entries each beside their neighbours. No `xcodegen` run |

**Fast paths:** `edit_steps → status_change` never reaches the pair check. A26 tests that a category or child
change can't take that path. `check_patch` returns at once unless the patch upserts lines with references,
touches the `subcategories`/`schedules`/`payees`/`payeeRules` extras, or adds categories while definitions
exist.

## 5. Checks

| Check | Status | Evidence |
| --- | --- | --- |
| A1 | passed (engine) | `a1_a_legacy_budget_loads_saves_and_calculates_as_before`: a budget with no list and no references loads without a patch, saves through a store round trip and calculates the same summaries and report. Desktop, Android and iOS: “a budget without any reads as before” tests. Default CSV and entry steps are client UI, not built in wave 1 |
| A2 | passed (engine) | `a2_a3_a4_match_the_hand_computed_figures`: Food available 46000, card payment available 4000, Coffee spending 4000. `definitions_and_child_metadata_never_change_any_figure`: changing only the child leaves summaries (Oct, Nov), the Report and `reports::details` unchanged |
| A3 | passed (engine) | Same test: credit case Food −1500, credit overspending 1500, indicator credit, card reserve 5000. Cash case: indicator cash, next month's Ready to Assign 48500 (down 1500) |
| A8 | passed (engine) | `a8_rename_archive_and_restore_a_child_used_by_a_schedule_then_post_it`: the ID is stable across rename, archive and restore. The occurrence posts with `sc-coffee` while archived (one occurrence, one definition). A new entry choosing the archived child is refused |
| A26 | passed (engine core) | `a26_status_taps_keep_the_fast_path_and_a_stale_choice_never_rides_a_new_category`: a status edit goes through `status_change`, and a category or child change can't. A stale choice is cleared, never carried to a new category, on save. Assistant proposals, archive-while-editing UI and interrupted saves are later waves |
| A36 | passed (engine) | `a36_ids_are_allocated_checked_and_retried_without_duplicates`: reserved values, empty suffix, over 100 bytes, collisions both ways, identical retry is a no-op, conflicting retry fails, readable older IDs load |
| A16 | partial (engine only) | `saving_lines_keeps_identity_on_the_first_line_and_children_where_they_hold` and `duplicates_drop_inactive_children_and_never_copy_line_identity`: the first line keeps its object, new lines have no bank IDs or reimbursement links, collapse keeps the survivor. Client split editors (dirty state, resizing, Save & add another) are unexecuted: no UI this wave |
| A20 | partial (engine only) | `category_deletion_payee_rules_and_templates_never_keep_another_parents_child`: a template whose parent changes loses the child, the occurrence carries none, and `legId` isn't copied. Per-platform schedule editors and proposals are unexecuted |
| B01, B04 | unexecuted | Owned by the other 03a agent (payee choice). This wave only supplies `resolveDefault` and the `payees`/`payeeRules` `subcategoryId` reads they will use |
| Crossed-pair rejection | passed | `crossed_and_ineligible_new_pairs_are_refused_everywhere`: `upsert_transaction`, `commands::apply`, `apply_steps`, the store's `commit_edit`, the draft commit, payees, rules and templates |
| Accounting invariant | passed | `definitions_and_child_metadata_never_change_any_figure` |
| Shared fixture on each client | passed | Rust `stored_choices_read_as_the_shared_fixture_expects`, desktop `categories.test.ts`, Android `SubcategoriesTest`, iOS `SubcategoriesTests` |

## 6. Tests run

| Area | Command | Result |
| --- | --- | --- |
| Rust | `cd crates && CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` | core lib 696 passed, 1 failed, 2 ignored. Core integration tests 52 passed. Services 314 + 14 passed. Total 1,076 passed vs a baseline of 1,055: 22 new tests pass (19 subcategory tests, 3 split identity tests) and the i18n test moved from passed to failed. The one failure is the expected `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`, missing exactly the 13 keys in `inventory/03a-part1.md` |
| Desktop | `cd desktop && npx tsc --noEmit -p tsconfig.json && npx vitest run` | tsc clean. 104 files, 1,207 passed (baseline 1,203, plus 4) |
| Tauri | `cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml` | Finished, 1 existing warning |
| Android | `cd android && … gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` | 619 passed, 0 failed (baseline 615, plus 4) |
| iOS | `xcodebuild … -destination id=<UrBudget-03a> -derivedDataPath build/dd … test` | `** TEST SUCCEEDED **`, 419 tests, 0 failures (baseline 415, plus 4 in `SubcategoriesTests`), on a new “UrBudget-03a” iPhone 17 simulator (iOS 27.0). No `.xcstrings` changed |

## 7. UI references

None this wave: no screen, sheet or control was added or changed.

## 8. Outstanding work and dependencies

- **Screens** (03a later waves):
  - pickers and category management (create, rename, archive, restore, list with ordinals);
  - register and report UI;
  - the schedule editor;
  - rule settings.
- **Client draft handling:**
  - Desktop TS and older phones still change a category without clearing the child. Check and Draft modes
    tolerate an inherited stale child (it reads as plain), so those edits are not blocked. The editors should
    clear it when the category changes.
  - Client split editors should use the rules in `split_identity.rs`.
- **Desktop undo of a deleted line with an unknown or crossed stale reference:** the draft commit (Draft mode)
  refuses to re-add it, so that undo would show an error. Archived choices do come back. The fix for the desktop
  integration wave is a history flag on the push (01).
- **Unchecked path:** mobile `save` uses `store.save` instead of `commit_edit` when heavy extras changed, so
  pairs are not checked there (01).
- **Orphans:** a deleted category's definitions remain until 03b's section 3.5 work (03b).
- **Assistant:** `assistant/proposals.rs::part()` rebuilds splits from scratch and loses line identity. It should
  use `split_identity::rebuild` (01/03b). Proposals setting a label must be refused (A26, later).
- **Reimbursement markers** on schedule occurrences are kept as before (05/03b decide).
- **Not in wave 1:** reimbursement, replacement/conversion, sync merge of definitions, and imports carrying
  children (03b, 04, 01).
- **Conservative rule:** a multi-step edit that picks child X and archives X in the same edit is refused at the
  `commit_edit` check. Documented, not changed.
- **Translations:** 13 Rust keys for the localization pass (inventory).

## 9. Defects found

- None outside this brief. One fix to my own first draft: posting stripped the provider split `id` from
  occurrences, which broke
  `ynab::tests::imported_schedule_roles_survive_legacy_load_due_posting_and_explicit_clear`. The `id` is now kept.
