# Optional subcategories for spending

Implementation handoff for Opus 5.5 · Revised 17 December 2026 · Design only

Reconciled with [remote main at `1ca6915`](https://github.com/urbudget/urbudget/commit/1ca6915da674c453a021245635b1a35a71aa4e68) after both rounds of Opus and Gemini review. This revision supersedes the handoff based on `a22b23d`. Before implementation, compare the working branch with this baseline and reuse any newer equivalents. Preserve unrelated work.

**What changed on main.** The [interactive reports work](2026-12-14-interactive-reports.md) introduced pinned selections and origin state. Reimbursements now distinguish deleting a new deposit from unlinking an existing one. Mobile has a fast path for status edits and indexes transfer sides separately. Display formatting can now hide whole-unit decimals. The implementation below accounts for all five changes.

## 1. What to deliver

Give a person **one funded envelope and an optional breakdown of what it bought**. Implement the full path on iOS, Android and desktop, using the same Rust logic. A budget with no subcategories keeps its current workflow, report layout and saved values.

**Acceptance walkthrough**

1. Under Everyday, create Food & Drinks, set a monthly target of $500 and assign $500. Open its settings and add Groceries, Coffee and Restaurants. Only Food & Drinks appears as a funded row.
2. Enter a $40 card purchase. Search for Coffee, select **Food & Drinks › Coffee** once and save. The envelope has $460 left and the payment category gained $40. The Coffee breakdown shows $40 spent. There is no Coffee balance.
3. Enter a $10 Food & Drinks purchase with no further choice. It saves without a warning. Select Food & Drinks in Spending. See $50 total, Coffee $40 and No subcategory $10. Select Coffee to see the $40 line and open its original transaction.
4. Change Coffee to Restaurants. The report moves $40 between rows. Every amount on the budget, account and card payment screens stays identical. Undo, redo and verify on another device.
5. Archive Restaurants. Past spending remains visible. The entry picker stops offering it for new purchases. Restore it and see one continuous history.
6. Set a saved payee default to Food & Drinks › Coffee. Pick that payee in a new transaction. Show the choice before saving and let the person explicitly select Food & Drinks alone. Repeat with an imported café purchase and an explicit bank rule. Check the current month's Spending breakdown from the budget category.
7. Open the same category from a pinned month in Spending. Visit a child, open the register, change a matching line and go back. Keep the original month and group. Refresh the figures and the matching rows together.
8. In a separate test budget, replace a funded Coffee category with Food & Drinks. Turn on **Keep as a subcategory**, inspect the impact on prior months and confirm once. Check the moved history, settings and schedules. Undo the entire operation.
9. Label the same purchase differently on two offline devices. After sync, see the merging device's choice and a recovery note without being asked to resolve a label. Ask the assistant how much went to Coffee. Verify the same figure through a scoped MCP report.

### Scope and trade-offs

**Release sequence.** Ship a compatibility release on all three platforms first. It preserves detail and fixes editing, with new subcategory controls disabled. The following feature release is **v1** throughout this plan. A person who never sets up subcategories gets no new entry step.

**V1.** Include one optional child per eligible split, management, entry and schedules, explicit payee defaults and rules, bank refund offers, The usual, reimbursements, register filtering, category activity, Spending, dedicated CSV, backup and restore. Include automatic resolution of competing labels, opt-in **Keep as a subcategory** during replacement and scoped assistant and MCP reads. Keep new SMS Review entries parent-only. Budget separate work for rule preview parity, refund matching and widget updates in slices C and D.

**Outside v1.** Learned child defaults, arbitrary nesting, multiple tags per line, independent child funding, automatic migration of old budgets and assistant-authored label changes.

### Product decisions for this implementation

| Situation | Behavior on all three clients |
| --- | --- |
| Create and manage | In an ordinary category's settings, show **Subcategories** with Add, Rename, Archive and Restore. Explain once that every item spends from this category. Show active items in creation order, archived items behind a disclosure. No permanent child deletion or reparenting in v1. |
| Pick while entering spending | Keep the parent directly selectable. Offer an accessible way to browse its children and a one-step search by child or full path. Include the group if paths collide. An exact child match must not suppress **Create category**. |
| Show available money | Show the amount once on the parent. When a search isolates a child, qualify any amount as **Available in Food & Drinks**. Never display an independent child balance, funding meter or warning. |
| Change or clear | Choosing the parent alone explicitly removes the detail. Changing the parent or switching to Unassigned clears the old child. Changing only the amount, payee text, memo, date, flag or cleared status preserves a compatible choice. |
| Display history | Show the path on eligible lines and preserve the native summary for collapsed splits. **No subcategory** is a fully categorized reporting bucket. It never increments **Needs a category**. |
| Rename, hide or move | Rename updates the display of history by ID. A parent renamed or moved between groups keeps its children. Hiding a parent follows existing visibility rules. Archived children remain readable on existing lines, including when editing other fields. |
| Existing budgets | Opening or enabling the feature never rewrites history. Offer guidance on starting a new shared category and labeling past lines within the same parent. Only an explicit delete with replacement can offer **Keep as a subcategory**. Preview the resulting budget changes first. |
| Payee rule or default | Only an explicitly configured active child can autofill. Parent-only remains a valid deliberate choice. Existing categorized lines stay as entered on reapply. |
| Concurrent changes | Merge independent edits. For competing labels on the same unambiguous line under the same parent, or two renames of one child, the merging device keeps its own choice. Preserve the other version locally. Review genuine money and incompatible parent choices. |
| Assistant and MCP | Return subcategory detail only on explicit, scoped reads. Keep funding, assistant proposals and bank-text analysis parent-only. |

## 2. Work order and checkpoints

Use one shared contract. Each slice ends with a runnable build, passing focused tests and a short record of results. Keep unfinished controls out of public builds.

**Request tracking at implementation start.** Follow [the repository's Requests process](../../CLAUDE.md). Search all statuses for subcategories and shared category spending before adding anything. Link an existing request or add one if missing. Record the actual ID in implementation commits and PRs, then update its status as work progresses. Keep correspondence and contact details private. The tracker is in production. This design pass makes no tracker changes.

- [ ] **A · Establish the baseline.** Add the fixtures from section 8. Capture existing accounting, report and export behavior. Reproduce the metadata problems below before changing the editors.
- [ ] **B · Ship compatibility first.** Fix split preservation and collapse, tolerant reads, cleanup on changed saves, undo, direct patches and automation. Ship the Rust rule-save action, move desktop rule/default edits and category deletion to shared actions, and preserve definitions through Fresh Start, backups, imports and sync. Include the pair merge, recovery and conflict display in section 5.1. Exercise incoming labeled fixtures on all platforms with creation, conversion and new autofill disabled. Ship this as a separate release and record its build IDs.
- [ ] **C · Build the v1 core.** Implement definition workflows, conversion preview and apply, explicit payee choices, rule previews, bank refunds, repayment allocation and preview, the shared spending visitor, CSV and scoped assistant reads. Test the same JSON contracts through mobile and desktop. This work can proceed while compatibility builds roll out.
- [ ] **D · Complete the clients.** On each platform demonstrate create → select → save → inspect → edit first. Then finish conversion, schedules, rules and defaults, bank imports, The usual, bulk, returns, scoped assistant access, accessibility and recovery. Follow section 6.
- [ ] **E · Verify interoperability and enable v1.** Run sections 7–9 and satisfy the release conditions in section 5.2. Record the actual pre-feature, compatibility and v1 versions, measured performance, limitations and test results. Identify any unexecuted checks.

**Evidence on the baseline.** In disposable core fixtures at `1ca6915`, Fresh Start retained a split’s experimental child reference without its definition. Bulk Unassigned kept the stale ID. Removing a label on one copy and clearing the transaction on another produced a conflict. Two different label values displayed identically. From an initially plain Food default or rule, a concurrent switch to Dining and addition of Food › Bakery produced Dining › Bakery with no conflict in both merge orders. Reversal removed a dedicated new deposit. The A4 receipt already produced 44,500 available, 4,500 reserved and 5,500 net spending across three records and four lines. The existing replacement in A27 moved the reserve from 2,500 to 4,000 cents. In A23 the current carve accepted one allocation on a 99-line deposit and rejected two. That check used separate categories to exercise the current algorithm. The new subcategory workflow still needs implementation.

## 3. Shared model and mutations

Paths in this section are under `crates/urbudget-core/src/`. Use the existing extension maps so old budgets need no eager migration. Add a small typed `subcategories.rs` module, registered by `lib.rs`. Keep wire names consistent across platforms.

### 3.1 Wire format and identity

Extend the existing extras maps. Do not add a typed collection to `Patch`. The three clients recognize the existing typed collections and already transport `extras.set` and `extras.delete`. Keyed sync for this list still needs implementing in section 5. Example budget fields and a separate transaction fragment follow.

```json
{
  "subcategories": [
    { "id": "sc-groceries", "categoryId": "food", "name": "Groceries" },
    { "id": "sc-coffee", "categoryId": "food", "name": "Coffee" },
    { "id": "sc-old", "categoryId": "food", "name": "Old label", "archived": true }
  ],
  "payees": [
    { "id": "p-cafe", "name": "Corner Café", "categoryId": "food", "subcategoryId": "sc-coffee" }
  ],
  "payeeRules": [
    { "id": "rule-cafe", "match": "CORNER CAFE", "payee": "Corner Café", "categoryId": "food", "subcategoryId": "sc-coffee" }
  ]
}
```

```json
{
  "splits": [
    { "categoryId": "food", "subcategoryId": "sc-groceries", "amount": -4500 },
    { "categoryId": "food", "subcategoryId": "sc-coffee", "amount": -500 }
  ]
}
```

- Use `Budget.extra["subcategories"]` for the ordered list and `Split.extra["subcategoryId"]` for the optional reference. A single-category purchase still has one split. Never add a second reference to the transaction header. Leave `Assignment`, `Category.target`, category order and the engine's category indices alone.
- Omit absent fields on new writes. Read a missing list as empty, missing or null reference as no detail, and missing `archived` as false. Preserve unrelated and unknown keys. Index by ID and parent once per revision. Keep `schemaVersion` and SQLite `user_version` unchanged.
- Allocate `sc-` plus a fresh opaque ID from the client's ID generator or `budgets::new_id` once before a retryable create or conversion. Never use the name or position. Rust must check the complete candidate against every category ID, existing definition ID and reserved value such as `__rta`, even with the prefix. Reject an empty suffix, overlong ID or collision and generate a new candidate before retrying. A retry of the same create with identical ID and payload is idempotent. A conflicting payload fails. Apply the reciprocal collision check on category creation. Resolve older/imported IDs by typed lookup, never by prefix alone.
- For authored definitions require one immutable, existing ordinary parent. Exclude payment categories and `workflows::placeholder`, including imported Uncategorized. Enforce at most 5,000 definitions, 1–100 UTF-8 bytes per ID and 1–200 bytes per trimmed name. Expose the private `domain.rs` helpers at crate scope or factor them out. Keep internal name spacing for display. Compare by splitting on Unicode whitespace, joining with one space and applying Rust's Unicode lowercase, with no locale-specific folding. Rust is authoritative. Test the same example keys on each client.
- Reject duplicate names within a parent on interactive creation or rename, including archived matches. Offer Restore for an archived match. Allow the same name under different parents. A duplicate display name from independent offline additions must remain loadable. Preserve both IDs, show disambiguating suffixes in stable ID order and invite a rename. Never combine histories by matching labels.
- A stored choice requires a category-backed expense or refund with a budget side. For a boundary transfer use the side counted by Spending. Exclude transfers within one side, transfers to or from invested accounts excluded by `reports.rs`, tracking-only entries, card payments, starting balances, Unassigned and placeholders. Keep existing category assignments on excluded lines intact. An unselected child changes no classification.

### 3.2 Validate changes without locking older budgets

Implement a shared resolver with three outcomes, **valid**, **plain** and **unavailable**. Carry valid archived choices for history. Distinguish an explicit clear from an absent field in a partial update. Use these rules for transactions, schedule templates, saved payees and payee rules.

| Boundary | Required behavior |
| --- | --- |
| Open, calculate, report, decrypt, restore, sync | Keep `domain::validate` and schedule reads tolerant of orphaned definitions, dangling or wrong-parent references, archives and duplicate display names. Enforce structural bounds and types without making referential validity a load condition. Ignore ambiguous definitions when resolving. Do not weaken existing accounting validation. |
| Stale data already on disk | Preserve the raw field on read. Use **No subcategory** for the real parent's spending. Compute an inline **Subcategory unavailable** indicator in the relevant editor with Clear or a valid replacement. No load-time patch, auto-save, widget failure or sync echo. Edits to unrelated fields remain possible. |
| Explicit new selection | In `validate_write(before, after, touched)` reject unknown, mismatched, inactive or invalid newly selected pairs and owner changes. Recheck at the transaction boundary. A selection archived by another device before save needs a refreshed choice. |
| Inherited stale value | On a deliberate category, rule, default or line save clear an inherited incompatible child before validation, including when the parent or eligibility changes. Explicitly choosing the same parent without a child clears it. An unchanged valid or historically archived choice survives a programmatic restatement. Status-only edits, unrelated patches and reads leave stale fields untouched. Never guess a replacement from a name. |
| Authorized historical copy | Undo, redo, restore, unchanged posted history, an occurrence of an existing template and repayment of an archived expense can carry the original archived choice. A new independent duplicate or default cannot. |

**Where checks run**

1. Centralize pair assignment and cleanup beside `ledger::set_category` and `reimburse::clean_links`. Handle split JSON and typed splits. Capture old pairs before mutation. Restrict comparisons to changed records and references affected by a changed definition or eligibility. Avoid cloning or validating the entire budget for every line.
2. Cover `workflows::apply`, `upsert_transaction`, `commands::apply` and both variants of `commands::apply_steps`. A raw `Step::Patch` can change schedules, payees or rules without a transaction upsert. Check after each step that later steps consume and at the final boundary. Typed commands returning a patch can normalize the changed records. Keep the client and stored result identical.
3. In `store.rs` check proposed user changes against the persisted state in `commit_edit` before updating the draft or hidden fields. Also guard the direct `commit_inner` path for drafts. A prepared patch alone proves nothing about eligibility. `finish_edit` passes one for every light edit. Only the narrowly checked `edit_steps → status_change` path can skip the pair check and reuse cached totals. Test that a category or child change cannot take that path. Keep undo and redo via `edit_patch` lossless. Distinguish trusted replay, sync adoption and restore from new user choices at the call site.
4. Mobile `edit_budget` returns a diff. Desktop `push` only receives `Applied` from `apply_patch` or `replace_draft`. For desktop local edits clear incompatible fields before dispatch in TypeScript or use a Rust command returning the updated patch. Check the proposed draft before acknowledging it and again at commit. Never silently fix a pushed draft behind the window.
5. Apply the same rules to `schedules::apply` before posting occurrences, `bank_import::apply`, SMS adds and `assistant/proposals.rs::Change::run`. Preserve old, unrelated malformed references on incidental edits. Avoid automatic changes while merely opening a schedule, viewing an import or calculating a preview.

### 3.3 Definitions, editing and schedules

- Implement `createSubcategory`, `renameSubcategory` and `setSubcategoryArchived` as shared Rust workflow actions. Use the existing guard, expected revision and one undo step per operation. Use `transform → api.action → budget_action → db.change` on desktop. Keep the parent stable during retries. No in-place mutation of mobile JSON arrays.
- **Fix line identity first.** A split starts from the original object on its first line and a clean object on every new line. Collapsing retains the actual surviving line, including when the first line was removed. Preserve compatible `id`, source, bank IDs, memo, transfer fields and reimbursement markers. Never clone unique or linked metadata to every child. Clean invalid links and detail only when their semantics change. If a rewrite has no reliable correspondence, show what would be lost before approval.
- Retain choices in template creation, future dates, editing, pause, skip, early entry and posting. Validate the saved template and the materialized line. An existing archived reference can recur until changed. For `bulk/duplicate` remove inactive children and keep main's stripping of `reimburses` and `reimbursementDeposit`.
- For `bulk` with `operation: "category"` keep `value` as parent ID or sentinel and add optional `subcategoryId` beside it. Parent-only clears prior detail. Validate the entire selection before writing. Preserve rejection of transfers and split records. Require eligible budget-side lines for child picks and explicit confirmation for reconciled edits using the existing UI safeguards and a checked command flag. Report the actual changed count. A rejected selection changes nothing.

### 3.4 Manual refunds and reimbursements

A manual categorized refund reduces the chosen child's spending. A plain parent refund reduces **No subcategory**. Retain negative rows. For linked reimbursements in `reimburse.rs` use this order.

1. Keep `left` and the existing category-level `shares` pass authoritative. Keep payment eligibility, `link`, `can_return`, `overpaid` and `review_repayments` unchanged. The category and amount of every payout must agree with a run without labels.
2. For each parent payout `P`, group eligible original lines by resolved child including plain, in first appearance order. Use `spent_by_category`'s negative non-transfer filter. Ignore positive discount lines. Coalesce repeated child IDs. Deduct eligible prior linked returns for that pair, flooring each outstanding weight at zero.
3. Let `W` be the sum of weights. Allocate `min(P,W)` proportionally using integer arithmetic, largest remainder and the existing first-appearance tie break. Put any `P − min(P,W)` on plain, coalescing it with any existing plain share. Never divide by zero. An earlier plain $25 repayment against $45 Groceries and $5 Coffee leaves $25 payable. The next $25 allocates $22.50 and $2.50. Do not retroactively rewrite that old plain return. Later edits never reopen settled debt.
4. In `line` and every branch of `carve` explicitly set or remove the child even on an exact amount and same-parent reuse. Keep the original remainder's metadata. Set `reimburses` plus `reimbursementDeposit` on **every** allocated line, true for a dedicated new deposit and false for an existing deposit. Retain main's purchase account/payee defaults and unavailable-account handling.
5. Add a read-only `reimbursementPreview` taking the same full input as `reimburse`, including amount and deposit choice. Allocate a new deposit ID once and reuse it through preview and apply. Keep the existing expense-only `reimbursement` query. Factor one planner out of `reimburse`. Simulate on a copy and count final lines after carving, including untouched lines, before running the final split-limit validation. Give a specific 100-line explanation on overflow. The current generic validation error can incorrectly suggest a missing category. If over 100, retry **from the original** using category-only shares. If still over 100, refuse without writing. The common overflow case is carving into an existing deposit. Return proposed allocations, final count, `reducedDetail` and `previewKey`.
6. Show the proposed allocations. Require an explicit **Use category totals only** confirmation for reduced detail. Since `reimburse::Request` denies unknown fields, add a defaulted optional `confirmedPreviewKey` and update Rust constructors. Bind the preview in the UI to the open budget, current revision or queued draft, and form inputs. In Rust fingerprint the normalized request excluding the key, the expense, linked repayments, target deposit, relevant definitions and planned allocation including count and reduction. Exclude generated timestamps. Recompute inside the actual write, under the normal store guard. Never trust client amounts for individual allocations.
7. Preserve the write transports. Mobile `commands::apply("reimburse", …)` returns `Result<Outcome, String>`. Desktop `reimburse_transaction` returns `Result<Patch, String>` via `db.change`. Use stable error prefixes followed by a localized sentence. A rejected write never returns a preview object, mutates a draft, creates an undo step or publishes a success.

   | Recomputed state | Write result and client behavior |
   | --- | --- |
   | Valid, full detail and no key, or a current confirmed fallback | Apply once. One undo restores the prior deposit and links. An older request with no key can still save full detail. |
   | Reduced detail with no confirmation | Return `CONFIRM_REDUCED_DETAIL:` and query `reimbursementPreview` again. |
   | A supplied key no longer matches, including a fallback that now fits in full | Return `STALE_PREVIEW:`. Discard the key and query again. |
   | Invalid input, missing deposit or even category-only allocation exceeds 100 | Return the applicable validation error. Keep the form editable. No silent truncation or retry loop. |

   On either coded error, intercept the raw prefix before generic error formatting. Reload the latest budget when needed, preserve the form, clear old consent and run a fresh read without the key. Show the new result and require a new submit. If the ordinary revision guard fires first, handle its existing `CONFLICT:` flow, then refresh. Never automatically retry a previously confirmed write. Invalidate previews after any input or draft change and ignore stale responses.
8. Use `reimburse::reverse` and its `Delete`, `Unlink` and `Choose` states. Default reversal removes a dedicated new deposit. Unlink on a carved deposit keeps its lines and labels and removes both link markers. Legacy unmarked deposits require a choice before deletion. Preserve imported and mixed-deposit protections.

### 3.5 Parent deletion, adoption and fresh starts

Route parent deletion on every platform, including desktop setup, through Rust `deleteCategory`. Retire `budgetEdits.ts`'s duplicate logic after auditing local callers. Compute use from assignments, transactions, schedules, definitions, saved defaults, rules and loan references. Show counts, the Hide alternative, any loss of detail and the impact of replacement. Standard deletion keeps main's money handling. Clear obsolete references and remove the old definitions only as part of the approved deletion. Never cascade deletion on an unrelated repair.

**Keep as a subcategory in v1.** Add an unchecked option in the existing replacement dialog. Offer it only when source and destination are distinct ordinary, non-placeholder spending categories and the source has no children, including archived ones. Exclude payment categories, Unassigned, Ready to Assign and sources with unresolved child history until repaired. Hide, Cancel and ordinary replacement remain available. Never convert on import, sync, a proposal or an old action with the option absent.

1. Send `id` (source), `replacement` (destination) and the optional `keepAsSubcategory` object to the new read `categoryReplacementPreview` and the existing `deleteCategory` action. The option contains `mode`, `id` and, for creation, `name`. Default the proposed name to the source name. Use `create` with a preallocated ID, `reuse` for a chosen existing active child or `restore` for a chosen archived child under the destination. On a name collision explicitly offer a different name or the matching ID, disambiguate duplicates and warn that reuse combines histories. Enforce section 3.1 limits and ownership before mutation.
2. Build both preview and commit from the same Rust transformation. Capture **only** the original source split positions and setting IDs before replacement. Run the existing assignment merge with checked arithmetic, metadata handling, category order cleanup, movements and loan replacement exactly once. The destination retains its own target. No target, assignment or loan is attached to a child.
3. Within that operation create, reuse or restore the child and label eligible moved expense, refund, linked reimbursement and scheduled splits, payee defaults and rules. Keep ineligible moved records at parent level. Preserve links and split identities. Never relabel pre-existing destination lines or rules. Show the number of labeled and excluded lines, templates, defaults, rules and affected loans.
4. Compare before and after for affected months from the earliest changed assignment or posting through the later of the current month and last affected month, including the next rollover. Include any future assignments and changes to availability, Ready to Assign, overspending and payment reserves. Show a summary with expandable monthly figures and the loss of the source target. A $40 card purchase against $25 assigned to Coffee can become fully covered if the replacement has at least $15 spare. This effect also occurs in plain replacement. Compare conversion against **the same replacement without the option** to prove the label adds no financial effect.
5. Return `previewKey` alongside the impact. For conversion require the action's top-level `confirmedPreviewKey` to equal that key. Bind it to both category IDs, option, impacted records and calculated results, excluding generated timestamps and the key itself. Recompute at submission and reject changed inputs or results with `STALE_PREVIEW:`. Refresh and ask again. Cancellation, overflow, stale references and name conflicts leave all records untouched. Apply in one guarded action and one undo step, restoring order, movements, archived state, targets, assignments and all references on undo.

Add `subcategories` to `fresh_start::create`'s explicit allowlist. Preserve valid archived definitions, retained pending/future lines, templates and explicit defaults. On desktop keep `newBudget.ts` in parity or use the shared constructor after proving equivalent opening balances, retention, source and setup behavior. `prepare` alone does not copy the list. Test patch, compact backup, restore, light copies, undo, redo and recovery. Definition-only edits must not rewrite historical transactions.

### 3.6 Explicit payee choices and import rules

Keep one origin for each pair. A user's save, an explicit default, a winning payee rule and a historical suggestion are different sources. Never take a category from one and a child from another.

| Input | Resolution in v1 |
| --- | --- |
| Manual choice | An explicitly selected parent, child or Unassigned wins. Editor payee autofill must remember whether its source was a saved default or last use. Only a saved default supplies a child. A later manual clear stays cleared. |
| New or reapplied rule | Preserve `payee_rule`'s word-start, longest-match and list-order ties. Refactor `apply_rule` and `fill_category` to supply the winning rule's pair, or the eligible saved default pair when main would fall back to a default. Keep today's criteria for fresh inflows, bank wording and explicit Unassigned. No label for a missing or `__rta` owner. |
| Apply to existing | Only fill eligible empty or placeholder lines. Never backfill an already categorized plain line, even for the same parent. Preserve current rename behavior. Preview counts and applied counts must agree. |
| Archived, deleted or mismatched configured child | Keep the valid parent and show that the setting needs updating. Never silently switch to another child. Preserve archived references on old purchases. |
| Learned name or category, preset or quick entry | `KnownPayees`, `BankNames`, SMS templates and last-use suggestions stay parent-only. The usual may use an explicit active pair for its existing parent as described below. |

**Settings and preview parity.** Extend `savePayee`, `renamePayee`, rule application and merge paths. Introduce `savePayeeRule` in Rust with current match and duplicate checks. Preserve unknown keys and order. Distinguish replace, explicit clear and unchanged on merge-style upserts. On a payee merge keep the selected surviving default as a whole pair. Share the Rust reapply logic with a read-only `payeeRulePreview` that runs the same proposed settings and selection on a copy. Compare counts and affected IDs across Rust, desktop, iOS and Android for rename-only, fill-only, both and no-op. Replace independent client count calculations with the Rust result. Request counts for normal display and changed IDs for tests. Check the active revision and settings before applying. Refresh a stale preview instead of acting on an old count.

**Bank files and sync.** Keep bank file category columns, QIF labels and YNAB's group/category structure independent of user definitions. Bank files and SimpleFIN reach `bank_import.rs` and `fill_category`. Adding may fill an explicit pair. Matching must preserve the existing pair, protected source and transfer identifiers. Converting an expense to a broker transfer in `filed` removes ineligible detail. Retain stale-preview protection for split transfers. Only omit a label from a match hash if apply uses the latest stored split and a test proves concurrent relabels cannot be lost.

**Refund offers.** In `refund_offers` extend `RefundOf` with optional detail for preview. Preserve the current candidate set, including same-file purchases. Propagate detail only if all applicable candidates agree on the same eligible parent and active child. On apply, rederive from authoritative purchases and current choices. A returned client hint is not proof. Fill the child only when the refund actually inherits that parent. Never override a prefilled category. Ambiguous, missing or changed detail yields the parent alone or a refreshed preview when the match itself changed.

**Android bank messages.** A new SMS Review entry always saves the reviewed parent alone in v1, even if an explicit rule or saved default names a child under that parent. Keep `sms_import::Transaction`, `SplitLine`, `sms_templates`, saved analyses and assistant edits of open reviews parent-only. Retain `apply_batch`'s temporary removal of payees and rules for adds. Do not apply a child after restoring them. Preserve the reviewed fields, splits, transfers and original bank wording. A person can add a label later in the Register. A match preserves an existing transaction's detail and shows it separately. A stale, mismatched, archived or missing child on a referenced setting or match must never fail the batch. Retain normal missing-parent, malformed input and duplicate checks. Never inject a child into the strict SMS JSON.

**Widgets.** Keep Quick add's historical prefill, shopping runs, bills, availability and nudges parent-only. For The usual resolve an explicit rule or saved default at display and save time, only for the exact parent the shortcut will use. Never copy an arbitrary last-used child. Carry an optional intended ID and verify again at tap. If changed or archived, save the intended parent alone. Show the path on eligible Recent and usual rows. Preserve `categoryName` as parent, add optional fields to `widgets.rs` and each phone's snapshot types, and support older snapshots.

### 3.7 Scoped assistant and MCP reads in v1

**Write safety.** In `crates/urbudget-services/src/assistant/proposals.rs`, `Change::run` edits budgets directly. Cover account changes, split reconstruction in `part`, category edits, direct schedule changes, payee rule removal/recreation and parent deletion. Run eligible reimbursement cleanup and pair cleanup before validation. Share the logic between preview and apply. Same-parent restatement retains valid labels. Show affected counts, paths and any loss of detail in the local approval card. Preserve existing proposal tuple formats and old conversation files. Proposals stay parent-only and cannot request conversion. New records can still receive an explicit rule through the same core logic as manual entry.

**Read contract.** In `crates/urbudget-services/src/assistant/tools.rs` extend the existing four read tools in both their schemas and handlers. Require an explicit scope for detail. Omitted scope preserves current output. Keep `category` as the parent's name, with separate `subcategoryId` and `subcategory` values for resolved detail. Use existing decimal money strings. Resolve historical archives, disambiguate names by parent and ID and never treat plain spending as uncategorized. Reject a child in a funding category argument, including workbook filters. Do not let an unknown or wrong-parent ID silently broaden a query.

| Tool | Request and response |
| --- | --- |
| `get_setup` | Add optional `parentCategoryId` and pass args through the dispatcher to `get_setup`. A scoped call returns that parent's identity and its definitions with IDs, names and archive state. Use the normal setup response to discover a parent first. No full definition list on ordinary setup. |
| `get_report` | For spending by child require `from`, `to` and `parentCategoryId`. Respect `accountIds` and intersect with any `categoryIds` as in section 4. Call the shared breakdown before any top-40 truncation. Return the parent total and signed child rows, counts and plain bucket only. No transaction lines, memos or unrelated breakdowns. An optional `subcategory` selector narrows the result and exposes the selected subtotal separately. |
| `find_transactions` | Require `categoryId` for either opt-in, `includeSubcategories: true` or a `subcategory` selector. Apply the selector, parent and visible account side to the same split before pagination. Return matching line amounts and IDs in a scoped projection of `Names::row`. Use signed ledger amounts on matched lines. Keep the whole transaction amount distinct. Do not expose sibling labels, hidden memos or unrelated split paths. |
| `payee_history` | With the existing requested payees and explicit `parentCategoryId`, return eligible historical counts by child for that parent and the matching explicit default or rule pair if relevant. Identify counts as line occurrences. Never infer a new setting from history. Keep the existing payee limit. |

Use the section 4 selector for ID or plain. Reject unsupported selector/scope combinations at runtime, including JSON passed directly by MCP. Resolve names to IDs through setup before asking for totals. Keep `get_month`, targets, balances and proposal inputs parent-only. Use the exact report aggregate for questions about spending, never merchant-name estimates. Protect response size with explicit pagination for long lists and full-scope totals independent of page size.

**Data boundaries.** Update `prompt.rs`, tool descriptions, user-facing disclosures and the app guide in v1. Leave the existing `Names::row` projection used for selected transactions in prompts parent-only. Keep the `mcp.rs` read-only allowlist, honor `share_memos` and test both tools/list and tools/call. In `assistant/sms.rs` restrict the advertised `payee_history` schema and enforce the original payees-only arguments at dispatch, even if a model supplies extra keys. Neither SMS nor general prompts receive the list or label data automatically. Keep recovery copies and sync notes outside tool results.

## 4. Spending, register and export contracts

### 4.1 One calculation for totals, rows and detail

Extract a shared spending visitor from `reports.rs::calculate_with` for `details`, the new breakdown and CSV. Keep one implementation of ledger expansion, budget-side direction, range, account and category inclusion, investment and payment exclusions, refund signs, opening and Uncategorized handling. Avoid a second ledger pass in the full report. For scoped reads skip unrelated balance sheet, margin and `cash_age_history` work. Verify equality against existing full reports before removing duplicate logic.

Keep `reports::Report` unchanged. Add `subcategoryBreakdown` for a single parent, returning its rows and contributing lines from one revision and pass. Retain `reportDetails` for line-only callers. Month bounds suffice for grouped, flat and pinned-month category views. Pass the pin as both bounds. Preserve existing calendar day and payee queries without adding ignored fields to `reports::Filter`.

Example request and abbreviated response for A4. The actual lines also carry existing date, account, parent, payee and memo fields.

```json
{
  "from": "2026-10",
  "to": "2026-10",
  "accountIds": ["cash", "card"],
  "categoryIds": ["food"],
  "parentCategoryId": "food"
}
```

```json
{
  "parentCategoryId": "food",
  "total": 5500,
  "transactionCount": 3,
  "rows": [
    { "subcategoryId": "sc-groceries", "amount": 4000, "transactionCount": 2 },
    { "subcategoryId": "sc-coffee", "amount": 500, "transactionCount": 1 },
    { "subcategoryId": null, "amount": 1000, "transactionCount": 1 }
  ],
  "lines": [
    { "transactionId": "sale", "lineKey": "sale:0", "subcategoryId": "sc-groceries", "amount": 4500 },
    { "transactionId": "sale", "lineKey": "sale:1", "subcategoryId": "sc-coffee", "amount": 500 },
    { "transactionId": "plain", "lineKey": "plain:0", "subcategoryId": null, "amount": 1000 },
    { "transactionId": "refund", "lineKey": "refund:0", "subcategoryId": "sc-groceries", "amount": -500 }
  ]
}
```

- `parentCategoryId` narrows the existing scope. If the current filter excludes that parent, return no matching rows. An empty filter array currently means all. Do not turn an empty intersection into all. Use IDs in data, and resolve localized labels and archived state from the same revision.
- For `reportDetails` keep `dimension: "category"` and `key: "food"`. An omitted `subcategory` selector means all children and plain lines. `{"mode":"none"}` matches plain lines only. `{"mode":"id","id":"sc-coffee"}` matches that ID under the selected parent. Reject malformed or unrelated selectors. Previous category, payee and day requests continue to work. Parse the selector explicitly in a dedicated typed request. The existing `Filter` ignores unknown fields. Reject null, blank IDs, wrong owners and unsupported modes. Accept archived IDs for historical reports. Use the same selector for CSV and the register.
- Extend `reports::Contribution` with optional `subcategory_id` serialized as `subcategoryId` and a revision-scoped `lineKey` for **all three** `reportDetails` dimensions, `category`, `payee` and `day`. Resolve from the exact contributing split. Omit an absent ID on legacy detail rows and accept null or absent as plain. The dedicated breakdown uses explicit null for plain. Payee and Calendar resolve each row against its own category and child. Reject a child selector on those multi-parent requests in v1. Preserve the same information on desktop's local line queries.
- Preserve `ledger::saved_id` and carry the original split ordinal through `ledger::transactions` expansion without modifying persisted records. Build `lineKey` from the saved ID and that ordinal within the current revision. Never parse a generated leg ID or infer a line from equal amounts. On edit reload by saved ID and verify the revision. The ordinal cannot identify a line across edits.
- Count distinct saved transaction IDs per row and across the whole parent, including refunds. Row counts can overlap. Sum amounts using integer money. Retain zero-net rows with activity, refund-only rows and the plain row when applicable. Show signed rows even if the current donut omits zero or negative slices. Sort by descending net spending, then definition order. Put **No subcategory** last. Exclude individual zero-amount contributions before aggregating, just as `details` does.
- Honor both the current report filters and the parent. When the UI has no included accounts or categories, short-circuit locally and guard the adapter. Do not encode that state as the existing empty-array wildcard. Selecting a child filters the returned lines and subtotal locally. Keep the parent total and **All transactions** accessible.
- Key async data by budget ID, revision or draft, period, included IDs and parent. Keep the navigation state separate from that cache. Discard late replies, provide Retry and disable stale editor launches. Reuse one response per scope, virtualize long lists and measure memory on a large single-category history. If paging is needed, use one revision-bound result with stable cursors. Never issue a report per child.

### 4.2 Where the breakdown appears

- **Spending.** Open a parent from grouped or flat Category views and any existing pinned month category rows in Over time. Show the breakdown above the all-lines view when the parent has definitions or recorded detail. Keep signed and zero-net rows discoverable in the table. Selecting a row narrows the list. Open the saved transaction and return to the same month, filters, pin, group and scroll anchor. After relabeling, refresh both lists. If a selected row disappears, fall back to the parent. Payee and Calendar details also display paths. Keep Income vs. spending at group → category.
- **Budget.** Within an ordinary category's existing activity view show this month's net spending by subcategory, using the selected budget month, all eligible accounts and no report-specific exclusions. Activity can include movements that Spending excludes. Keep the original Activity total and lines unchanged, label the narrower subtotal **Spending** and explain any excluded movement. Never display available, assigned or progress per child. **View in register** must retain the selection.
- **Register.** Index exact `(categoryId, resolvedSubcategoryId)` pairs, the plain bucket and text paths for each visible split, including schedules and historical names. Keep transfer-side memo, flag and search isolation. Parent and child terms must match a single visible line. A register row still represents a whole transaction. Retain the child selector, exact account scope and dates in register targets and filters. Recompute on date, revision or rule changes. Never freeze an old set of transaction IDs. If an existing shortcut cannot carry the exact scope, extend it before enabling that link.
- **Back navigation.** Store a temporary origin with the report's view, filter IDs, period, pin, parent, child and scroll/focus anchor. Do not mutate saved filters. A successful edit invalidates amounts without dismissing the origin. Close only invalid levels on deletion, and clear all cross-budget state when switching budgets.

### 4.3 Export contracts

- Add a separate `subcategoryCsv` for the parent breakdown. Use the active month and account filters, parent and optional child selector. Emit `Month,CategoryId,Category,SubcategoryId,Subcategory,Amount` once and one row per month and active bucket with nonzero contributing lines, including archived and net-zero activity. Blank child fields mean plain spending. Omit parent subtotal rows. Use normal quoting, protect formula-like user-controlled text and keep invariant numeric amounts with two decimals, including `-50.00`. UI rounding must not leak into exports.
- Keep default `reportCsv` and the fixed 11-column `ynab::export_register_for` contract for YNAB and listed register CSV. Explain that this format omits labels and lists transactions. Use the dedicated export for split amounts or a lossless backup for full fidelity.
- In `crates/urbudget-services/src/assistant/workbook.rs` append **Subcategory** after Cleared in local transaction sheets when definitions or split references exist. Keep Amount at G, child at I, empty on reverse legs and plain rows. Extend local text filtering and inline positional tests. Keep model-facing tool inputs and returned data within section 3.7.

### 4.4 Route requests

- **Mobile.** Extend `commands::read` and contract tests for `subcategoryBreakdown`, `subcategoryCsv`, `reimbursementPreview`, `categoryReplacementPreview`, `payeeRulePreview` and the optional detail selector. `runtime.rs` dispatches `query_budget` to the shared reader. Use the existing native transport, expected revisions and one undoable `edit_budget` sequence. Pass reimbursement inputs directly as method parameters. Check raw coded failures on both adapters.
- **Desktop.** Add matching reads for the breakdown, all three previews and native save dialog export to `desktop/src-tauri/src/lib.rs` via `db.read(patch, …)` and register the handlers. Expose typed wrappers in `desktop/src/bridge.ts` respecting its queue and cancellation. Send the same nested `request` to `reimbursement_preview` and `reimburse_transaction`. Keep the latter on `db.change`. Use `budget_action` for replacement and rule changes. The breakdown already returns lines. Add a separate detail command only where needed. A canceled export leaves state untouched.

## 5. Sync, refresh and compatibility

### 5.1 Merge definitions and line detail safely

1. In `sync_merge.rs::extras` register `subcategories` using `keyed` by ID and a dedicated record kind. Preserve surviving order and independently added IDs. Merge independent rename and archive edits. Reject an attempted owner change from new writers. Preserve two independently created same-name IDs as described in 3.1.
2. Three-way compare transaction money groups without the child field for matching purposes only. Preserve main's existing atomic account, amount, status, split and transfer conflict semantics. Carry all other metadata, including bank import IDs and reimbursement links. Apply the same logic to schedule templates. Never place stripped projections in the final budget.
3. Establish correspondence by unique durable split IDs or proven unchanged ordered structure with unambiguous lines. A single retained plain purchase can be matched through a status edit. When identity is ambiguous, never transplant a child by position. A changed parent cannot inherit the old parent's label. An archive racing a posted line preserves that historical label.
4. **Automatic label resolution.** For corresponding lines under the same parent, equal values win once. If one differs from the common base, take that change, including a clear. Merge changes on distinct lines independently. A cleared status and a relabel must both survive. If both changed the same label differently, keep the merging device's local value, including an explicit clear. Use the same rule for competing renames of one definition and same-parent label disagreements on templates, defaults and rules. No blocking prompt for label-only disputes. Local means the copy merging the incoming cloud version, with the winner determined by sync order. Never infer edit times. Serialize against the latest cloud version, retry from the acknowledged base after a race and verify eventual convergence. For missing ancestry, do not interpret absent legacy data as an intentional clear. Prefer a sole valid label and use the local tie-break for two valid competing labels.
5. **Atomic defaults and rules.** In both `PAYEE` and `PAYEE_RULE` set `groups: &[&["categoryId", "subcategoryId"]]`. Compare the complete pair in `fields`. For a shared parent, apply step 4 to child-only differences before creating a generic conflict. Different competing parents, or a move against another device's relabel of the old parent, require one reviewed choice between complete pairs. Never combine the fields from opposite sides. Keep unrelated fields independently mergeable. `dedupe_payees` must retain the surviving same-name entry's whole pair and unknown fields. Test that path separately from a shared record ID.
6. **Remaining conflicts.** Review genuine conflicting money edits, ambiguous incompatible rewrites and divergent parent choices. Keep each selected side's linked data intact. Give `Names`, `shown` and `money` side-specific lookups, including both fields in the new grouped unit. Show full paths, plain and archived states and disambiguate identical names. Include both raw fields and presence in fingerprints. Preserve the review token and reject stale choices. Include unknown-kind fallbacks in all viewers.
7. Extend `restore` to recover definitions referenced by surviving lines, schedules, rules and defaults, and their missing parents when supported by the source versions. Repeat until stable with bounded visited IDs. Record actual repairs in `cx.notes` so the one-sided fast path cannot discard them. Respect deliberate deletion. Recheck new inconsistencies beside `review_repayments`, isolating pre-existing stale references. Do not force whole-budget recovery solely for a missing child or generate echo uploads for unchanged input.

**Recovery without a prompt.** Main does not always back up a losing remote value. Add a typed indication to `sync_merge::Merged` when a real competing remote label or name loses automatically. Keep the pure merge free of I/O. Clear this indication and any corresponding notes if the combined result is discarded for whole-version recovery. Do not infer the decision from translated notes.

- In `crates/urbudget-services/src/cloud/sync.rs` and `crates/urbudget-services/src/cloud/v2.rs`, after outstanding reviews resolve and before committing the merge or uploading, use `Store::backup_sync_version(remote)` once for the incoming version on this device. This also applies when local content is unchanged. Preserve any required pre-change local backup, write the remote recovery copy last and check that retention kept it. Keep the existing whole-budget resolution path separate. If backup fails, leave the prior state and pending cloud version intact for retry.
- Identify a retried merge by budget, cloud version and local revision. Reuse an existing verified recovery copy for that retry. After a successful merge, show a nonblocking sync note with the affected count and how to find the copy in Backups. Normal local retention applies. Do not promise permanent history. Prove the saved version contains the other choice, and verify a second sync creates neither a backup nor an upload.

### 5.2 Imports and older writers

- In `import_sync.rs`, YNAB refresh starts from a remote clone. Keep local definitions. Compare split arrays without the local-only child so an unrelated YNAB update does not create a false conflict. Reattach using a stable split ID or proven unchanged, unambiguous structure and the same parent. Preserve genuine competing monetary edits for review. Handle deleted parents and check references after `merge_review`. Show paths in `value_text` and schedule conflicts. **Replace from YNAB** is a different operation. Explain the loss of local-only detail and verify its backup.
- Test desktop 1.0.20, iOS 1.0.10 and Android 1.0.11 from [release status](../RELEASE-STATUS.md) separately from main. Replay both merge orders. Desktop `desktop-v1.0.20` rebuilds a rule without its child. Current editors can retain stale IDs and Fresh Start can drop the list. Include two independent additions that an older client may treat as one setting. Older conflict screens cannot render the new distinction. Passive field preservation alone is insufficient.
- **Release gate.** Ship B first on all platforms. Disable new subcategory creation, manual labeling, conversion, automatic labeling and scoped assistant reads in the **new compatibility builds**. Normal category assignment remains available. Continue to preserve incoming labels, including normal housekeeping on existing records. Record the actual published builds and test B ↔ v1 both ways before enabling v1. Waiting for an arbitrary number of days cannot establish compatibility.
- Distinguish local-only budgets from sync. On a local budget enable v1 after the compatibility release and platform checks. For synced budgets verify how older writers can be detected or kept from overwriting labeled data, including offline edits, reconnects and an old installation joining later. Test the same protection when enabling sync on a labeled local budget. If the client and service cannot enforce a safe writer floor, keep subcategory creation, manual labeling, conversion and automatic labeling disabled on new clients for that sync path until a tested protection exists. Preserve access, existing detail, export and recovery. Never strip labels to enable sync. Do not globally bump `SCHEMA_VERSION` as a shortcut. Local SQLite writes and encrypted payload validation are separate.
- Test fallback by hiding creation controls while retaining existing detail, export and recovery on a disposable copy. Never strip fields to make a downgrade appear successful. Document residual older-client limitations before release.

## 6. Client implementation checklists

Use the existing category picker in a scoped mode or provide a companion picker. Opt in only for capable entry, default, rule and filter contexts. Existing parent-only callers must still receive just a funding category. Never encode a composite choice in `categoryId`. Preserve a separate "all children" selection in filters and an explicit "parent only" choice in editors.

### iOS · SwiftUI

Root `ios/UrBudget/`. Test on a Mac with Xcode and the existing Rust build phase.

- [ ] **Data and guards.** Build the definition and selection index over `Core/JSON.swift` and `Core/BudgetModel.swift`. Use `Core/BudgetStore.swift` workflow/query methods. Verify `Core/BudgetPatch.swift` extras, light copies and undo. Add referenced definitions to the baseline tables in `Screens/Budget/BudgetForms.swift`. Do not rely on omitting a cleared field from a merged `upsertRecord`.
- [ ] **Category.** In `Screens/Budget/CategorySheet.swift` add management, monthly Spending and the shared deletion preview with the opt-in Keep as a subcategory choice, collision resolution and one-step undo. Include schedules and settings when deciding whether a category is used. Reset or key pending dialogs and names when a docked sheet changes owner. Keep arranging, replacement, Move money, loan and proposal selectors parent-only.
- [ ] **Entry.** Extend `UI/Pickers.swift` for single, split, scheduled, row, bulk, register filter and payee choices. In `Screens/Transactions/TransactionEditor.swift` update `SplitDraft`, original JSON, picker routes, payee selection, `fields`, dirty detection, `EditorCarry` and restore in `UI/WideLayout.swift`. Undo split must save from the retained object. Clear detail on Save & add another. In `Screens/Planning/ScheduleEditor.swift` fix `startSplit` and update its own fields list, record and repeating-save paths. Check `SchedulesView.swift`.
- [ ] **Register and payees.** Extend plain text search and side-specific indexing in `Core/RegisterIndex.swift`, `Screens/Transactions/TransactionsList.swift` and `RegisterTarget` in `Screens/Budget/BudgetView.swift`. Include the child in the register route and title. Update `Core/PayeeIndex.swift`, `Screens/Planning/PayeesView.swift` and `PlanningMath.swift` for default provenance, rule editing, Rust `payeeRulePreview` counts in place of `PayeeRulePreview.changes` and recent paths.
- [ ] **Reports.** Update `Screens/Reports/ReportModels.swift` (`ReportDrillTarget`, `drillModel` and `drillFromDetails`), `ReportBodies.swift` and `ReportsView.swift`. Reuse `ReportPage`, `ReportNavPage`, `PushedReport`, the current point selection and `ReportDrillView`. Decode optional contribution IDs for Payee and Calendar too. Include child scope in navigation, refresh tasks and register targets. Add a scoped `.fileExporter` to the drill. Preserve context on iPad pane changes.
- [ ] **Other surfaces.** Update `Screens/Transactions/ReimburseSheet.swift` to show the preview, retain a stable deposit ID and handle section 3.4 errors from `store.committing` before `attempt` or `BudgetStore.readable` turns them into display text. Check `Screens/Imports/ImportsSupport.swift` and `BankReview.swift`, `Screens/Sync/AccountSyncView.swift` for recovery notes and grouped choices, and local assistant cards. In `Widgets/WidgetModel.swift` use optional Codable fields with old/new round trips through `WidgetSync.swift`. Check `UsualPurchases.swift` and `WidgetIntents.swift` against the current saved budget.
- [ ] **Tests and build.** Extend `ios/UrBudgetTests/EngineEditTests.swift`, `ReportsTests.swift`, `PlanningTests.swift`, `ImportsTests.swift` and `WidgetTests.swift`. Add source files and shared fixture resources to the generator inputs in `ios/project.yml` where needed. Regenerate and include `ios/UrBudget.xcodeproj/project.pbxproj`. CI uses the checked-in project and an iPhone simulator. Add `shared/fixtures/**` to both applicable path filters in `.github/workflows/ios-native.yml`. Run iPad checks separately.

### Android · Kotlin and Jetpack Compose

Root `android/app/src/main/java/app/urbudget/nativeapp/`.

- [ ] **Data and guards.** Extend `BudgetViewModel.kt`, `BudgetRepository.kt` and `BudgetPatch.kt`. Register new workflow scopes in `BudgetEditGuard.kt` so unrelated background edits do not block a rename. Use a new array/object for changed extras because diffs use identity. Preserve the single-row fast path. Use a Rust action or `JSONObject.NULL` to clear keys in merge-based upserts. Replaced split objects can omit the key.
- [ ] **Category.** Add management, monthly Spending and the replacement preview, opt-in conversion, collision handling and undo in `ui/BudgetSheets.kt`. Check the no-confirmation path for an apparently unused category. Reset dialog state when previous/next changes the docked category. Extend `CategoryPickerSheet` only for intended callers.
- [ ] **Entry.** In `ui/TransactionsScreen.kt` change `TransactionDialog`, `SplitDraft`, `firstSplit`, collapse, `rawDraft`, bulk, `splitName`, chips and `ScheduleLine`. Preserve the existing compact chips and overflow count. Include definitions in `EditorCheckpoint.kt` baseline tables. A checkpoint is not an automatic form restore. Test actual recovery behavior and unsaved guards. Verify `ui/MoreScreen.kt`'s `ScheduleDialog` save override and scheduled list.
- [ ] **Register and automation.** Preserve `RegisterIndex.kt` primary and receiving-side search. Upgrade the separate flat `FiltersSheet` and `ui/PayeeScreen.kt` rule choices as well as the picker. Update `PayeeIndex.kt` for provenance and replace `PayeeRules.changes` counts with the Rust preview. In `ui/SmsAnalysisReview.kt` pass `allowSubcategories = false` to the reused transaction editor. Audit `smsEditable`, `smsEdited`, `SmsAnalysis.kt` and `BankTextsAssistant.kt` so internal edits never introduce a field rejected by the SMS schema. New SMS adds stay parent-only through save. Show existing match detail separately and test stale settings in a multi-message batch. Check `BankStatementView.kt`, `ui/BankReview.kt`, `UsualPurchases.kt` and `widgets/WidgetData.kt`.
- [ ] **Reports and sync.** Extend `ReportMath.kt`, `ui/ReportViews.kt` and `ui/ReportsScreen.kt`. Reuse `ChartPick`, `ReportOrigin`, `OriginSaver`, `DrillRequest` and `vm.await` in `ui/PageLoading.kt`. The existing drill closes on edit. Save its scope and restore after editing, add Retry and wire scoped document export. Extend `registerTarget`, `ui/BudgetScreen.kt` and the saveable state key in `ui/App.kt`. Map optional child IDs for Payee and Calendar. In `ui/Reimburse.kt` keep a stable deposit ID and refresh the preview on coded failures. Intercept them in the command path before `BudgetViewModel` stores a generic `retryOperation`. No retry of stale consent. Show recovery notes and remaining choices in `ui/CloudScreen.kt`.
- [ ] **Tests.** Add JVM coverage beside `BudgetPatchTest`, `RegisterIndexTest`, `ReportScopeTest`, `EditorCheckpointTest` and `SyncConflictSummaryTest`. Exercise the native bridge and Compose UI with instrumentation beside `NativeEngineTest` and `EngineEditUiTest`. Cover a compact phone and expanded/foldable width, including a resize during editing. Add `SmsAnalysisTest`, `BankTextsTest` and `EngineEditEquivalenceTest` cases covering section 3.6.

### Desktop · React, TypeScript and Tauri

Root `desktop/src/` except where noted. Cover Windows, macOS and Linux.

- [ ] **Bridge and settings.** Extend `types.ts` for definitions, splits, rules and payees. Keep the list in `patch.ts` extras. Add indexed choices to `categories.ts` and the section 4.4 bridge. In `App.tsx`, `forms.tsx`'s `CategoryForm`, `BudgetInspector.tsx` and `BudgetPage.tsx` wire management, stable dialog IDs across `AppliedChangeError` retries and the existing editing lock. Use the Rust delete action and shared use check in both `BudgetPage.tsx` and `SetupWalkthrough.tsx`. Offer Hide, plain replacement and opt-in conversion with preview, collision handling and undo. Keep `newBudget.ts` aligned with Fresh Start.
- [ ] **Picker and entry.** In `ui/Pickers.tsx` and `ui/Combobox.tsx` expose search state to filter the full index before applying the current 200-option limit. Lazy-browse children using keyboard-accessible controls outside listbox options. Preserve parent creation on exact child hits. Include both inline `TransactionRow.tsx` and full `forms.tsx` editors. Use stable row keys independent of array index. Carry the actual line through `split` and `removeLine`, clear on `reset`, and avoid Tab skipping a configured child choice. Capture the pair in `editorCheckpoint.ts`. Save schedules through `ScheduleDialog` and `Register.tsx`'s `saveSchedule`. `SchedulesModal.tsx` only displays them.
- [ ] **Register and payees.** Update `Register.tsx`, `RegisterToolbar.tsx`, `search.ts` and `SearchBox.tsx`. Index each posted and scheduled split's names and pairs rather than only the collapsed summary. Thread the child through `BulkBar.onRun` and `Register.run`. Use `PayeesPage.tsx`, `payees.ts`, `bankNames.ts` and `useLearnPayee.ts` to retain setting provenance and preserve unknown keys. Route both the per-payee editor and `RuleList` through `transform → api.action` for default and rule saves, including quick creation, replacement and clear. Remove whole-record reconstruction and raw `edit()` saves. Use the Rust preview for pending counts in place of `ruleChanges`. Check `BankImport.tsx`, `YnabImport.tsx` and local proposal cards.
- [ ] **Report navigation.** In `Reports.tsx` replace `selection.budget === budget` as a visibility gate with stable budget and route identity. Keep revision in the data key. Pass the actual included categories alongside the parent instead of replacing them. In `reports/Spending.tsx` and `reports/Inspection.tsx` wire grouped, flat and `usePoint` pinned-month paths. Extend `reports/TransactionsDialog.tsx` and `TransactionLines.tsx` with saved IDs, keyboard activation and an edit callback through `App.tsx`. Show Payee and Calendar paths from the same split. Map positive Rust spending to the signed line convention exactly once. Keep a return state above the unmounting Reports page. Extend `LineQuery`, `RegisterFilter` and `reportTransactionIds` to recompute after edits and date changes, with parity tests against Rust.
- [ ] **Refresh and conflicts.** Include definition changes in dependencies for `Reports.tsx`, the dialog, register, search, picker, `ActivityPopover.tsx`, `Reimburse.tsx` and payee pages. Update `reimbursements.ts` for preview, stable deposit ID, confirmation and reversal. In `Reimburse.tsx` handle both error prefixes before `errorText`. Keep the dialog open and re-query against the current draft. Preserve selected scope from Activity to register. Extend the kind union in `cloud.ts` and the name, about, boolean and safe fallback handling in `SyncConflicts.tsx`. Show recovery notes via `CloudSettings.tsx`. Keep Archive and Restore distinct from Close and Reopen.
- [ ] **Tests.** Add Vitest coverage beside `TransactionRow.test.tsx`, `TransactionForm.test.tsx`, `Register.test.tsx`, `search.test.tsx`, `patch.test.ts`, `reports/Navigation.test.tsx`, `reports/TransactionsDialog.test.tsx` and `SyncConflicts.test.tsx`. Test pending draft reads, canceling the export dialog, undo across a rename and restoring keyboard focus. Use the existing loading components required by `pageLoading.test.ts`.

## 7. Quality across clients

- **Text.** Follow [localization](../LOCALIZATION.md) and the [glossary](../LOCALIZATION-GLOSSARY.md). Add Subcategory, No subcategory, Keep as a subcategory, archive/restore, conflict, automatic resolution and recovery, confirmation, export, validation and accessibility strings across all supported languages. Use `Localizable.xcstrings`, Android string resources, desktop `i18n` and the shared Rust catalogs. Keep user labels literal. In Arabic mirror navigation, isolate each path component, and retain the established number and chart direction.
- **Accessibility.** Make select-parent and show-children independently discoverable. Announce the complete path, selected and archived state, and the owner of any balance. Support VoiceOver, TalkBack, keyboard activation, visible focus, large text and reduced motion. Use native touch targets of at least 44 pt on iOS and 48 dp on Android. Keep full names available when truncated.
- **Performance.** Capture before/after times in the same build mode for loading, picker search, saving a line, opening a report and applying sync. Use the existing large synthetic budget plus definitions, split-heavy receipts and monthly schedules. Index once per revision. Do not rebuild the whole register on every keystroke, run a report per row, or send an entire budget for a single mobile edit. Investigate material regressions against the existing test baselines.
- **Localization gates.** Use Archive/Restore for children, Hide/Show for categories and Close/Reopen for accounts. Update the glossary and English plus all 13 translations, including both Chinese variants. Follow Arabic bidi and placeholder rules, including isolated iOS substitutions, numbered Android placeholders and no literal right arrow in Arabic copy. Add iOS keys to the catalog before invoking the checker. Run the Rust string scans, `i18n/catalog.test.ts` and `StringResourcesTest.kt`.
- **Help.** Link from Subcategories to the practical example in `crates/urbudget-core/src/guide/content.rs`. Explain replacement and its budget effects, plain spending, archive, SMS entry, automatic label resolution and local backup retention, register CSV limitations and Replace from YNAB. Update `crates/urbudget-services/src/assistant/guide.md` for v1, including a question about Coffee spending and how to find the parent and child IDs. Verify quoted labels, topic count and search ranking against `guide.rs`. Update `web/public/getting-started/index.html` where applicable. From `web/` run `node scripts/app-guide.mjs` and include the regenerated phone guide.
- **Privacy.** Work with disposable files, synthetic names and isolated test devices. Never include private feedback in fixtures, logs, screenshots or commits. Preserve sync encryption and existing approval boundaries. Keep labels out of telemetry and unrequested assistant or MCP payloads. Make local workbook and widget disclosure clear.

## 8. Test fixtures and acceptance matrix

Add `shared/fixtures/subcategories.json` and `shared/fixtures/subcategories-expected.json` using the existing fixture loading patterns. Define baseline values by hand and compare every client against them. Store monetary values as integers. Use USD, October 2026, $1,000 starting cash, a zero-balance credit card linked to its payment category, $500 assigned to Food & Drinks and no prior carry. Run each scenario from a clean fixture unless specified.

| ID | Scenario | Required result |
| --- | --- | --- |
| A1 | Legacy budget, no list and no references | Same calculations, report totals, default CSV, entry steps and warnings. Loading alone produces no patch. |
| A2 | $40 Coffee purchase on credit | Food available $460, card payment reserve $40, Coffee spending $40. Changing only the child leaves every financial figure unchanged. |
| A3 | $450 cash groceries, then $65 coffee on credit | Food available −$15, credit overspending $15 and card reserve $50. Only the parent warns. Repeat with cash coffee and check next month's Unassigned falls by $15. |
| A4 | $45 Groceries and $5 Coffee on one card receipt, $10 cash with no detail, $5 Groceries refund on that card | Food spent $55, available $445, card reserve $45. Groceries $40, Coffee $5, plain $10. Three saved transactions and four contributing lines. Card-only total $45, cash-only total $10. |
| A5 | A4 receipt alone, two $25 returns | Each splits $22.50 and $2.50. Dedicated reversal deletes one deposit and reopens $25. On a separate run unlink a carved deposit, keep its labels and reopen $25. Verify legacy Choose, both markers, cancellation, undo and redo. |
| A6 | Two 1-cent lines under one parent, then a 1-cent reimbursement | First line wins the tie. The second cent clears the remaining child. Repeat with another funded parent and compare the category allocations to the legacy algorithm. |
| A7 | Two same-amount lines on one receipt with different children and a transfer leg | Each detail selects just its own line. The internal transfer contributes zero. Both open the original record. A child-only search cannot match another parent's line. |
| A8 | Rename, archive and restore a child used by a schedule, then post it | Past and scheduled lines resolve to the same ID. No duplicate definition or payment. A new entry cannot select the archived child. |
| A9 | Prior-month purchase, current-month refund, then exclude the parent | The refund-only month shows a negative row. Combined months retain a zero-net row with activity. Excluding the parent yields no rows, including in CSV. |
| A10 | Clear, change parent, hide, delete with replacement and undo | No stale or crossed pairs. Restore order, definitions, schedules, assignments, payee defaults and rules. Relabeling alone leaves every monetary result unchanged. |
| A11 | Concurrent additions, disjoint edits, competing labels, explicit clear and two renames | Independent additions survive. Relabeling and bank clearing on a third device both survive. For competing labels or renames the merging device retains its own change without a dialog. Run both directions, verify the other copy and require convergence after two further syncs. Genuine money conflicts still show both paths. Include simultaneous repayments. |
| A12 | Backup and reopen, fresh start, imported match, edit after stale revision, and rollback to a compatible reader | The draft is recoverable. Retained lines keep their valid child, split metadata and source links. Stale choices never overwrite newer money edits. |
| A13 | Saved default, different rule, archived default, explicit clear, last use and reapply | Exactly one source supplies the pair. Manual choices win. Learning and reapply never fill a categorized line. Compare proposed and applied changed IDs and counts for a single rule and all rules on all clients. |
| A14 | Parent referenced only by a schedule, definition or default | No silent unused delete, including setup. Hide keeps history. Confirmed replacement clears affected references in one undoable edit. No automatic conversion. |
| A15 | Pre-feature, compatibility and v1 clients change parents, delete, start fresh, reconnect and sync | Test both merge orders. Unavailable details load and can be repaired. Reproduce legacy loss on isolated copies. Compatibility builds preserve fields without exposing creation. Verify the section 5.2 gate on a returning or newly joined old writer. |
| A16 | Split, remove the first line and collapse on all clients, then repeat for a schedule | The retained original object's valid fields survive. New rows have no duplicated bank IDs or reimbursement links. Test label-only dirty state, retry, resizing and Save & add another. |
| A17 | Café expense with an explicit Coffee rule through file, SimpleFIN, SMS and manual entry | File, SimpleFIN and manual autofill use the rule on eligible gaps only. New SMS entries keep the reviewed parent alone even when the rule matches. Test edits, splits, a changed category and a preserved existing match. No manual parent-only choice is overwritten. |
| A18 | Danske and Boursorama bank categories, with no local rule | No inferred child. Check a refund with agreed, mixed and archived candidates. Preserve the approved label of an existing matched purchase. |
| A19 | Mobile authors a rule, old and new desktop clients edit it separately | Reproduce any field loss on the old version. New clients retain compatible labels, clear incompatible ones and preserve other keys. Verify explicit clearing on both phones. |
| A20 | Edit the parent of a labeled schedule on each platform and via a proposal, then post | No stale detail on template or occurrence, no duplicate payment. A label-only schedule edit persists after restart. |
| A21 | Desktop inline, full and setup edits, then report → register → editor → back | Window, pushed draft and reopened file agree immediately. Changing dates recomputes the filter. The pin and scope survive. No stale choices after a definition-only rename. |
| A22 | The usual, Quick add, widget snapshot and archived setting | The usual uses the exact active configured pair. Archive before tap falls back to the parent. Quick add never learns detail. Old widgets and older snapshots remain readable. |
| A23 | Existing deposit with 98, 99 or 100 free lines. First line $60, others $1 each. Reimburse the A4 receipt for $50 | The $45 and $5 allocations produce 100, 101 or 102 lines. At 98 save both. At 99 preview 100 lines with one $50 parent share and require confirmation. At 100 even the parent gives 101, so refuse. Verify a share spanning free lines, prior plain returns and stale same-parent reuse separately. |
| A24 | Zero split, refund-only period, equal purchase and refund, excluded accounts and parent | No row for zero-only activity. Retain offsetting activity. Empty intersections never reveal unrelated spending. Same totals on screens, selected lines and export. |
| A25 | Arabic, whole-unit currency, formula-like labels, duplicate names and identical receipt amounts | Display local formatting. Export two decimals, preserve negative numeric amounts and protect text. Distinct line keys and paths remain accessible. |
| A26 | Assistant edits, archive while editing, status-only sync and interrupted saves | Preserve eligible fields and warn before a lossy rewrite. Proposals cannot set a label or request conversion. A stale choice cannot overwrite a new category or slow the status-only fast path into a budget-wide scan. |
| A27 | Replace funded Coffee with Food & Drinks, with and without Keep as a subcategory | Start with $25 assigned to Coffee, $40 charged to it, $475 assigned to Food & Drinks and no other activity. Both replacements give $500 assigned, $460 available and $40 reserved, up from $25 reserved. Only conversion creates a Coffee path for the moved purchase, schedules, rules and defaults. A pre-existing plain destination purchase stays plain on a separate run. Undo restores both original categories and the $25 reserve. |
| A28 | Conversion safeguards | Test active-name reuse, archive restoration, different name, source with children, disabled payment and Ready to Assign destinations, overflow, stale preview, cancel, redo and sync. No partial changes or double assignments. A stale preview requires new consent. |
| A29 | Payee and rule each start at Food without a child. A moves to Dining. B chooses Food › Bakery | For each record ID show one complete pair per side and review once. Never save Dining › Bakery. Repeat starting at Coffee, clearing on the moving side. Same-parent competing labels use A11. A payee rename against a new child merges independently. Same-name additions retain one intact default. |
| A30 | Reimbursement write from mobile and Tauri with stale or missing consent | A 99-line deposit from A23 requires `CONFIRM_REDUCED_DETAIL:` when the key is missing. Change the allocation or target after preview and expect `STALE_PREVIEW:` for a mismatched key, or the existing revision conflict if it fires first. Verify a fresh read, no raw code on screen, no auto-retry, no mutation until resubmission and exactly one undo step. |
| A31 | Saved bank-text review with two entries and an invalid child on a setting or match | Add the reviewed parent alone and preserve match metadata. Neither a mismatched nor a missing child prevents the batch. A genuinely missing reviewed category still rejects atomically. Test a split and a changed rule while review is open. |
| A32 | Category, Payee and Calendar details for the same A4 purchase, plus a second parent with its own Coffee | All three dimensions expose the same per-line IDs, signed amounts and saved transaction for that receipt. Payee and day display both paths correctly. Check archived and plain rows, omitted optional IDs and invalid multi-parent selectors. |
| A33 | Ask the assistant and MCP for Coffee in A4, a plain-only filter, setup and payee history | Both clients return Coffee `5.00`, plain `10.00`, parent `55.00`. A scoped transaction search shows `-5.00` on the `-50.00` purchase. Match section 4 totals and signs with account filters. Return only the requested parent's definitions, matched labels and payee counts. |
| A34 | Assistant and MCP calls with omitted, malformed, excluded and wrong-parent scope | No accidental label disclosure, cross-split matches, broad results on bad input or extra MCP tools. Test disabled memo sharing, selected-transaction prompts, forged SMS tool arguments and old conversations. A child ID in a funding argument fails. |
| A35 | Automatic resolution with unchanged local budget, interrupted backup, retry and whole-version fallback | Keep a restorable remote copy before accepting the automatic result. Fail safely on disk or retention errors. Verify the other label in an isolated restore, one recovery note on success and no duplicate backup or upload on a no-op sync. Discarded merges generate no false notes. |
| A36 | ID allocation, category collisions and repeated creates | Reject reserved values, empty suffixes, IDs over 100 bytes and collisions in both directions. Retry using the same validated ID and identical payload without duplication. Preserve readable older IDs. |

**Accounting invariant.** For every fixture, and for seeded generated budgets in `desktop/src-tauri/tests/performance.rs`, compare identical posted ledgers before and after stripping only definition and child metadata. Hash financial summaries and the ordinary `Report` with identical dates, currencies, filters and ordering. Exclude the optional breakdown itself. For reimbursements compare grouped category allocations and financial outcomes, since splitting a deposit changes its line count. For conversion, compare the same source and destination after ordinary replacement and after opt-in conversion. The control in A27 explicitly allows a reserve change relative to the two separate envelopes.

**Invariants.** For every case compare current and next month's summaries, Ready to Assign, cash and credit overspending, payment reserve, target progress, upcoming obligations, account balances and existing report totals. For every displayed parent, row amounts, matching contribution amounts and exported breakdown amounts must reconcile under identical filters. Add malformed IDs, duplicate names, an excluded account, a payment transfer, a 100-line boundary receipt and a parent-only schedule. Validate after save, undo, redo, sync and restore.

## 9. Verification and delivery

Run from the repository root unless a directory is shown. Match the branch's CI if scripts change. Use disposable files and test identities. Keep this implementation separate from release and production operations.

**Shared engine, adapters and catalogs**

```sh
cargo test --locked --manifest-path crates/Cargo.toml
cargo test --locked --manifest-path desktop/src-tauri/Cargo.toml --test performance -- --ignored --nocapture
node ios/scripts/check-translations.mjs
```

Extend `shared/fixtures/patch-cases.json` with a list-only change, explicit clear and inverse. Run focused API tests for selectors, schedule patching, saving and clearing defaults, side-specific transfer visibility, reference restoration, replacement preview, coded reimbursement errors and legacy app round trips. Exercise the four read tools through the assistant dispatcher and MCP JSON-RPC. Include negative SMS and prompt projection tests.

**Local sync harness** on the supported Windows runner using [the sync workflow](../../.github/workflows/sync-v2.yml) and installed test dependencies

```sh
cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa
cd web
node scripts/sync-v2-instances.mjs --rounds 300
node scripts/sync-v2-instances.mjs --legacy
cd ..
```

Add A11, A15, A19, A27, A29 and A35 to the harness. The legacy protocol run alone does not simulate old feature writers. Build a separate client at each recorded release commit, retain distinct binary paths and extend the harness as needed to mix versions. Cover each real editor as well as the Rust processes. Test with local services and isolated data.

**Desktop** in `desktop/` with the repository dependencies installed

```sh
npm run check
npm run qa:data
npm run qa
```

Extend `scripts/qa/make-qa-budget.mjs` with an opt-in labeled variant and keep a plain control. Run both through the real Tauri bridge. Check the native save dialog, register return, keyboard edits, window state and reopened file. Use the supported QA host and repeat platform-specific smoke checks on Windows, macOS and Linux.

**Android** in `android/` with JDK 17 and the existing SDK, NDK and Rust targets

```sh
bash gradlew --no-daemon :app:testDebugUnitTest :app:lintDebug :app:lintRelease :app:assembleDebug :app:assembleRelease
bash gradlew --no-daemon :app:assembleDebugAndroidTest
```

On Windows use `.\gradlew.bat`. Run the new instrumented tests against a disposable emulator with the matching ABI using the existing [Android test instructions](../../android/README.md). Building the test APK alone does not exercise the UI.

**iOS** on macOS with simulator ID in `DEVICE_ID`, matching the [native iOS workflow](../../.github/workflows/ios-native.yml)

```sh
xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination "id=$DEVICE_ID" -derivedDataPath build CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- test
xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -configuration Release -destination 'generic/platform=iOS' -derivedDataPath build CODE_SIGNING_ALLOWED=NO build
```

Run the applicable simulator tests on both iPhone and iPad. If a host lacks Xcode or an emulator, use the matching CI or device runner and report the unverified steps accurately.

**Cross-device final walkthrough**

1. On desktop create the definitions and A4. Sync the test budget. On iOS verify the two register line paths, parent total, account filters, CSV and an edit from the Coffee detail.
2. Rename Coffee on iOS and change the next scheduled purchase. On Android verify both, enter a split receipt, apply a rule and export its breakdown. On desktop compare the same scope and open the original record from its pinned month.
3. Run the offline and mixed-version cases from A11, A15, A29 and A35. Exercise automatic resolution, recovery, full-pair review and retry. Confirm all three copies converge without a second change on resync.
4. Test legacy entry with no definitions, Arabic with large text, an interrupted edit and an archived setting. Check default reversal and unlink separately on each platform.
5. Exercise A23 with fresh and stale consent. Convert a separate category on one platform, undo locally, redo, then sync and verify the same history on the other two. Run A33 through the assistant and MCP on a fresh A4 fixture.
6. Report changed paths, verified versions, test results, screenshots of entry, replacement preview, breakdown and recovery, a sample CSV and remaining compatibility risks. Update current app guides and user-facing release notes for implemented behavior only. Distinguish implemented work, deferred options and anything not verified.
