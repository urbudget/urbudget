# UrBudget financial simplification plan

Prepared 19 December 2026 · Proposed work · Applies to desktop, iOS, Android and the shared Rust crates

**Fix the single-transaction clearing shortcut first.** It can create a whole-budget sync question from an ordinary local edit and an unrelated rename. The next fix is to make the surplus shown for a category agree with Quick Assign. Both can ship before the larger refactor.

Keep local SQLite, offline editing, encrypted snapshot sync, backups and the three native clients. The main simplification is to give each financial decision one owner and retire the competing implementations. Preserve the ability to work offline and the speed of routine edits.

| Delivery | Changes | Completion signal |
| --- | --- | --- |
| First fixes | 1A, then 1B and 1C. Start automated checks in Phase 6 immediately. | All 15 status cases pass and all 144 surplus comparisons agree. |
| Recovery and consolidation | 1D, 2A–2B and 3A–3C in small changes | Recover a stale confirmation safely. One calculation supplies every migrated view and edit. |
| Sync and compatibility | 4A–4B, then 5A–5C with Phase 6 release checks | No silent duplicate posting or unapproved shortage in the history suite. Independent edits survive reconnect and restart. |

## Review findings and release priorities

The review covered the working tree based on `fd2641fd` on `claude/release-2026-12-integration`. There were 364 Git status entries before this plan, including 25 untracked entries. The checkout contains other work. The commit alone cannot reproduce this review.

| Priority | Reproduced behavior | Consequence and decision |
| --- | --- | --- |
| **P0 · Statement confirmation** | With $1,000 opening cash, reconcile January 12 while a January 9 debit of $100 is uncleared. Clear it after reconciliation. The ordinary edit retires the confirmation. The optimized edit retains it after reopening despite only $900 cleared through January 12. The same happens on the cutoff date. | Renaming the budget on a second copy triggers `budget/validation` in both orders and both core merge entry points. A whole-version choice can discard independent work. Fix the local write first. Keep the merge check. |
| **P1 · Today's cleared balance** | On January 15, clearing a January 20 debit of $100 returns $900 cleared without the separate $1,000 through-today figure. With a future $25 debit already cleared, clearing $100 today leaves today's figure at $1,000 until recalculation. The correct figure is $900. | A reconciliation screen can start from the wrong amount. The reopened totals were correct. Fix the immediate reply and its cached copy, including the reverse toggle. |
| **P1 · Target surplus** | With a snoozed $100 monthly target and $150 assigned, desktop's surplus calculation returns $0. Rust preview and application both return $50 to Unassigned. | The month overview can hide the action or understate its effect. Preserve the engine's rule. Show the same removable amount on the row, in filters, in the overview and in the matching preview. |

P0 and P1 express the proposed release order. The first finding concerns persisted evidence and a potentially destructive resolution. No automatic loss of a transaction was observed. The second concerns an edit reply. The third concerns the amount advertised before a person chooses an action.

### Why these escaped

- The [native edit service](../../crates/urbudget-services/src/runtime.rs#L1415) calls [the optimized status edit](../../crates/urbudget-core/src/store.rs#L1365). It reviews a transaction-only patch and updates two totals. The [ordinary edit](../../crates/urbudget-core/src/store.rs#L1564) also checks the account's statement, and [full calculation](../../crates/urbudget-core/src/engine.rs#L163) computes the balance through the requested day. A status change can affect all three things. The existing [status test](../../crates/urbudget-services/src/runtime.rs#L699) covers ordinary edits, retry, undo and redo. The new cases introduce a cutoff or future posting.
- The [desktop surplus helper](../../desktop/src/effectiveTarget.ts#L52) returns zero when the period is absent. [Month Overview](../../desktop/src/MonthOverview.tsx#L214) uses the resulting count to show the action. [Rust](../../crates/urbudget-core/src/workflows.rs#L149) deliberately considers the unsnoozed goal for Reduce Overfunding. An [existing test](../../crates/urbudget-core/src/target_changes/tests.rs#L350) confirms the intended distinction from Underfunded. [Android](../../android/app/src/main/java/app/urbudget/nativeapp/CategoryStatus.kt#L165) and [iOS](../../ios/UrBudget/Core/CategoryStatus.swift#L163) have similar logic. Verify their behavior with the same rows before claiming a platform defect.
- Sync already checks the proposed combination [after financial choices](../../crates/urbudget-core/src/sync_merge/financial_review.rs#L5). It cannot safely guess why a statement conflicts with its own postings. A new rule to ignore the confirmation during merge would hide the local defect.

### What was tested in this review

| Check | Working tree | Isolated experiment |
| --- | --- | --- |
| Existing tests | 1,169 core unit, 106 budget review, 7 service and 80 desktop tests passed. Three core timing tests ignored. | Repeated 106 budget review cases and one native status/undo/redo test. All passed. |
| New SQLite, native service and merge comparisons | 6 passed, 9 failed across 15 checks. Several checks exercise the same defect at different boundaries. | All 15 passed after a conservative fallback in a temporary source copy. |
| Desktop surplus versus Rust preview and application | 34 mismatches in 144 combinations, all snoozed. Rust preview and application agreed in every case. | No target behavior changed in the experiment. |

The 1,362 existing tests counted above passed on the reviewed tree. The new comparison failures are separate. The 144 cases cover three target kinds, two snooze states, four assigned amounts, two carry inputs and three spending amounts. They deliberately stress boundaries. They do not estimate user incidence. The review used temporary SQLite stores, the native service API and the actual desktop TypeScript calculation. It did not run phone screens, live sync, mixed installed versions, performance trials or hosted CI. The experimental change was discarded. Production code is unchanged.

## Implementation sequence

Each numbered change below should be independently reviewable. The first two fixes can proceed in parallel once the baseline is reproducible. Keep tests and their fix together in each pull request. Keep later extractions separate from intentional behavior changes.

### Phase 1 · Establish a reproducible baseline and close the known gaps

**1A · Release engineering.** Inventory the exact source, fixture and workflow changes needed by the fixes, including untracked [financial checks](../../crates/urbudget-core/src/financial.rs), [merge checks](../../crates/urbudget-core/src/sync_merge/ledger_review.rs), [review tests](../../crates/urbudget-core/tests/budget_review_codex.rs), [assignment fixture](../../shared/fixtures/assignment-confirmation.json) and [release gate](../../.github/workflows/financial-integrity.yml). Include dependencies such as the current Planner module where required. Isolate unrelated changes. Verify a fresh checkout builds and discovers the same suites. Record the exact revision, platform versions and skipped tests.

**1B · Core and native storage.** Port the new status comparisons into `store.rs`, service runtime tests and the merge regression suite. First reproduce each failure. As a small containment change, decline the optimized path if the account has a statement marker, the entry is after the effective day, or the account has a separate through-today balance. Route through the normal edit before changing any cached row. Resolve the effective day exactly as full calculation does, including calls without an explicit day. Retain the existing exclusions for linked transfers and reconciled rows. Add the native API regression beside the existing status test and the two-device case in [the financial histories](../../crates/urbudget-core/tests/review/histories.rs).

The temporary experiment tested this deliberately broad fallback. Measure taps on 50,000 transactions with and without a statement before shipping. If the fallback is too expensive, narrow eligibility only after proving equivalent results. Preserve the safe route as rollback.

**Exit check.** Compare the returned summary, patch, inverse, marker, reopened state and next cached edit with the ordinary path. Test both toggle directions before, on and after the cutoff, future entries, rollover, an unrelated second-device rename, a stale token and undo/redo. The rename and status must both survive without a whole-version question. A genuinely conflicting new statement must still require review.

**1C · Core and client teams.** Extract the calculation behind Reduce Overfunding into a pure per-category function taking the existing month, history and assignment index. Expose its result on the calculated category row and reuse it in Quick Assign. Compute once per request, with no extra full-budget calculation per row. Adapt desktop, iOS and Android to consume the field. Preserve hidden-category scope, card reserves, linked loan minimums and earlier scheduled commitments. Preserve snooze for Underfunded.

**Exit check.** Promote the 144 cases to shared fixtures or a deterministic generator with representative hand-checked examples. For identical category selection, require the sum of displayed removable amounts to equal the preview reduction and the committed assignment delta. Exercise a snoozed category alone and alongside a regular surplus. The $150 example offers $50, keeps $100 and remains snoozed. Test each platform's visible action and amount.

**1D · Existing data.** Check a synthetic older file with a stale marker, one with a valid legacy marker and one with a changed balance but no posting digest. Compare the saved version against its own postings before combining it. Offer a backed-up, explicit review of a provably inconsistent confirmation on the affected account. Preserve unaffected accounts and all transactions. Do not invent a historical digest, create a balancing entry or automatically discard a version. Confirm a second open and sync is stable. If a new or changed confirmation is valid in its source version but fails only after merging, keep the conflict. That case needs a user decision about the proposed combination. Ship this recovery separately if it delays prevention.

### Phase 2 · Give every edit one financial decision

Depends on 1B. Owners are core, native services and the desktop bridge.

**2A · Establish one result for an edit.** Start with the status change as a small example. Prepare the candidate against the saved revision and explicit calculation day. Compute its full financial effects, its review requirements, forward and inverse patches, and summary from the same final state. Allow persistence only after validation and review. Recheck the token under the write lock. If the token, date or reviewed inputs changed, return a fresh review. Keep uncommitted drafts recoverable.

**2B · Move one entry point at a time.** Reuse the current [commands](../../crates/urbudget-core/src/commands.rs#L499), [edit review](../../crates/urbudget-core/src/edit_review.rs) and [store](../../crates/urbudget-core/src/store.rs#L1203). First move native steps and desktop draft commits, then imports and schedules, then undo/redo and full edits. A valid intermediate step can still need its own checks. Remove repeated work only when an equivalent check demonstrably survives.

| Origin | Rules to preserve |
| --- | --- |
| User action, import or schedule | Apply domain rules, check loan evidence, protect reconciled edits and retire invalidated local confirmations. Preview and commit must agree. |
| Undo and redo | Keep exact history, including preserved metadata and the schema floor. Respect required approvals and the recovery file. |
| Clean download or explicit restore | Keep identity, file compatibility, draft checks and backup requirements. Do not reinterpret imported history as a new local action. |
| Combined sync result | Check both approved histories after all choices. Preserve unresolved revisions. Save budget, ancestry and any outgoing intent atomically where the protocol requires it. |

**Exit check.** Run the same logical edits through each applicable entry point and compare financial effects after reopening. Inject a failed write, stale token, repeated delivery and mid-edit day change. Require no partial saved edit, no extra movement and no lost recovery draft. Keep the existing route available per entry point until that comparison passes. Remove the redundant implementation when the switch is complete.

### Phase 3 · Move repeated calculations into the existing engine

Depends on 1C. Can proceed alongside Phase 2. Owners are the engine and the three client teams.

**3A · Budget summaries.** Build month funding totals from the same rows as the budget page. Replace the independent calculations in [desktop](../../desktop/src/MonthOverview.tsx#L59), [iOS](../../ios/UrBudget/Screens/Budget/UnassignedSheet.swift#L48) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/MonthFunding.kt#L26). Share the signed cash calculation and cumulative future commitments used by [assignment capacity](../../crates/urbudget-core/src/engine.rs#L84) and [sync](../../crates/urbudget-core/src/financial.rs#L251). Preserve the distinct rules for local limits, intentional overspending and new combined shortfalls.

**3B · Projections.** [Planner already consumes Forecast](../../crates/urbudget-core/src/plan.rs#L135). Extend [the current projection](../../crates/urbudget-core/src/reports.rs#L479) to return selected-account opening cash, ordered rows, daily known and projected balances, and Due now. Replace arithmetic in [TypeScript](../../desktop/src/reports/Forecast.tsx#L127), [Swift](../../ios/UrBudget/Screens/Reports/ReportModels.swift#L2829) and [Kotlin](../../android/app/src/main/java/app/urbudget/nativeapp/ReportMath.kt#L2826). Keep formatting and interaction local. For live slider input, measure response time and either use a cancellable local engine call or an explicitly tested temporary preview that reconciles to the engine before acceptance.

**3C · Scheduled money.** Reuse [ledger postings](../../crates/urbudget-core/src/ledger.rs#L9) and the [linked-loan occurrence decision](../../crates/urbudget-core/src/loan_writes.rs#L1461) in projection and posting. Share dates, amounts, source account, peer account and occurrence identity. Keep projection read-only. Preserve Planner's monthly treatment of known spending and Forecast's distinct spending assumptions. Compare known obligations across screens, without requiring every estimate to be identical.

**Exit check.** The three clients must agree to the cent on common fixtures. Include account subsets, transfers in both directions, mixed splits, rounding, hidden and snoozed categories, a change of month, three- versus twelve-month chart windows and 72 loan catch-up cases. Check both the intermediate cash minimum and closing cash. Remove superseded production formulas after verifying parity.

### Phase 4 · Make stored evidence and review decisions explicit

Depends on the write contracts in Phase 2. Owners are core, storage and client adapters.

**4A · Type the highest-risk data first.** Read statement confirmations, assignment approvals, transfer import references and repayment links through small Rust types. Add a type only with an actual consuming rule. Preserve unknown keys and the existing on-disk names. Treat unsupported evidence as requiring review when a decision depends on it. A date-and-balance-only legacy confirmation cannot prove which offsetting entries were present. Test round trips through edits, backup, restore and a second device.

**4B · Separate decision meanings.** Today [one or two transfers](../../crates/urbudget-core/src/sync_merge/financial_review.rs#L194) uses the same `local` and `cloud` values as choosing a device. Introduce distinct choices for version, transfer count and funding plan. Translate the old values only at the compatibility boundary, with the matching question and fingerprint. A device preference must never answer a transfer-count question. Keep the existing [service guard](../../crates/urbudget-services/src/cloud/v2.rs#L3337). Derive backup requirements from what the selected decision discards.

**Exit check.** Read legacy and current snapshots and retain unrelated metadata. Round-trip both transfer choices through the desktop, iOS and Android adapters. Reject missing, stale, substituted and bulk answers to transfer count. Reject unsupported actions safely on older builds. No schema increase in this phase unless a compatibility test demonstrates the need and a migration is reviewed separately.

### Phase 5 · Narrow sync's responsibilities

Depends on Phases 2 and 4 plus the shared cash calculation in 3A. Owners are core merge and cloud services.

**5A · Reuse financial decisions.** Keep the last shared version, local version and remote version as inputs. Keep transport responsible for revision checks, delivery, retry and receipts. Use one reviewed decision for related financial records. Start with [bank evidence](../../crates/urbudget-core/src/sync_merge/ledger_review.rs#L60) and opposite imports. Then handle assignment plans and repayment links. Preserve the difference between a candidate bank match and proof of identity. Equal dates and amounts alone must never merge two legitimate payments.

**5B · Make reviews as small as safety allows.** Return either a validated candidate or a review with the affected records, options and consequences. Do not persist a provisional candidate. Keep valid answers when another question appears and expire answers when their underlying facts change. Preserve unrelated edits when the smaller choice satisfies final validation. Keep explicit whole-budget replacement with a verified backup for combinations that cannot be separated safely.

**5C · Protect delivery and compatibility.** Keep the [durable outgoing intent](../../crates/urbudget-core/src/sync_storage.rs#L539) and [atomic received save](../../crates/urbudget-core/src/store.rs#L1888). Preserve draft and recovery checks, deletion, restore and retries after a lost receipt. An operation ID on an assignment is evidence about that movement. It is insufficient to replay arbitrary historical commands. Defer an event log, a new sync protocol and removal of the [legacy route](../../crates/urbudget-services/src/cloud/sync.rs#L784). Reconsider legacy retirement only after testing migration and returning offline devices against the supported client policy.

**Exit check.** Send A then B and B then A, with C offline. Repeat upload and download, interrupt before and after acknowledgement, restart, then reconnect C. The same decisions must give the same postings, balances and commitments. A second idle sync creates no revision. An unresolved review changes neither saved financial version. A rejected answer retains the current question. Restore a backup and verify the displaced data can be recovered.

### Phase 6 · Make prevention part of delivery

Start the tests with Phase 1. Expand them with each change. Owners are the teams changing the rule and release engineering.

| When | Required evidence proposed for the change |
| --- | --- |
| Each pull request | Reproduce the defect before the fix. Keep a positive control. Compare the optimized and ordinary paths against hand-checked amounts and reopened data. For changed client contracts, consume the same fixture in every affected client. |
| Merge and protocol changes | Extend [generated histories](../../crates/urbudget-core/tests/review/histories.rs#L88) beyond the current 2,048 cases. Include edits to the same account on all three devices, approvals across rollover, undo after sync, interrupted saves, bank re-import and changes to cleared status. Retain the failing seed and a minimized case. |
| Integration | Extend the existing [local Worker and independent-client tests](../../.github/workflows/sync-v2.yml) with real financial commands and reviewed answers. Include a returning older client. Include protocol fixture changes in the workflow triggers even when they only touch shared files. |
| Release candidate | Use one clean revision. Run the [financial integrity job](../../.github/workflows/financial-integrity.yml), [app validation](../../.github/workflows/app.yml), [Android](../../.github/workflows/android-native.yml) and [iOS](../../.github/workflows/ios-native.yml) tests. Exercise a local upgrade, backup and restore, and check edit latency and memory against the baseline on representative devices. |

Track the number of remaining client-side monetary formulas, edits that bypass final validation, unexplained result differences and whole-version reviews on independent edits in the synthetic suite. Set their expected values per migration. For the migrated cases require zero unexplained differences, zero unexpected whole-version reviews and removal of the superseded arithmetic. A rising test count alone does not establish those properties.

### Release and rollback

- Ship 1B and 1C as small fixes once their tests pass. An old file with a stale marker remains a documented recovery concern until 1D is verified.
- For each extraction, compare the two implementations on identical input in tests. Switch one consumer at a time. Roll back that consumer if amounts differ, a commitment disappears or measured latency exceeds the agreed budget. Keep financial validation enabled and use the full edit route when in doubt.
- Checkpoint before changing persisted evidence. Where the old client cannot preserve it, stop rollout and keep the previous supported format. Never roll back by overwriting a newer budget with an older snapshot.
- Keep this phase focused on the named behaviors. Revisit a larger redesign only if a specific remaining failure cannot be expressed safely using the current model.

## Reproduction and handoff

The accompanying archive, `Financial-simplification-review.zip`, contains `checks.rs`, `targets.rs`, `targets.cjs`, the local runners and filtered logs. Its checks are external to this repository until ported. Run from the project root with cached Rust dependencies and desktop dependencies installed. Set `REVIEW` to the extracted archive directory. The first and third commands return a nonzero status on the reviewed tree because they detect the discrepancies. Run them separately.

```sh
python3 "$REVIEW/check.py"
python3 "$REVIEW/check.py" --targets > "$REVIEW/rows.log"
node "$REVIEW/targets.cjs" "$REVIEW/rows.log"
python3 "$REVIEW/trial.py"
```

The last command builds a temporary copy with the conservative fallback and removes that copy on exit. It exercises the status cases only, plus the budget review and existing native undo/redo regression. The target comparison is separate.

**First change to start.** Turn the January 9 debit, January 12 statement and independent rename into a permanent regression. Add the future debit and reverse toggle. Implement 1B in the same pull request and require the normal and optimized outcomes to agree before merging.
