# Real-time sync readiness review

> This is the original review, before the fixes. See the [implementation and recheck](implementation.md) for current results.

21 December 2026 · [Previous implementation](../operations.md) · [Executable cases](../../../../web/scripts/sync-v2-structural.mjs) · [Results by mode](results.md)

**Hold the production rollout.** The delivery checks passed. The shared engine can still accept an obsolete whole transaction, misstate category allocations, or stop processing a budget. Devices can show a clean sync status after accepting the wrong values. The problems also reproduce on snapshots with live notifications disabled, so the existing sync path needs the fixes too.

This review used the working tree based on `fd2641fd`, including uncommitted changes. All test devices, accounts and data were synthetic. There was no production connection, deployment or change to sync settings.

## What happened to the two reported fixes

- **Identical writes and Undo passed.** Two offline writers explicitly cleared the same transaction. The second also changed the payee. Undo from the first preserved both changes. The [original tests](../../../../crates/urbudget-core/tests/atomic_operations.rs) also passed for identical memos and clears with and without other changes. This applies to new writer-aware saves. A historical snapshot without writer IDs cannot reveal an overwrite that left its bytes unchanged.
- **Independent edits passed on the original command path.** A deleted assignment target no longer suppresses a separate transaction command in the same save. The [control](../../../../web/scripts/sync-v2-structural.mjs#L414) kept a new purchase. The same two commands recovered from a failed commit lost the purchase. Operation boundaries still depend on how the client reached the writer.

## Release blockers

### 1. A second creation of the same transaction erases later changes

[Scheduled correction](../../../../web/scripts/sync-v2-structural.mjs#L48) · [Automatic posting](../../../../web/scripts/sync-v2-structural.mjs#L393) · [Bank import](../../../../web/scripts/sync-v2-structural.mjs#L270)

Two devices posted the same occurrence offline. On one device the user corrected a $10 expense to $13.50, cleared it and added a memo. That device uploaded first. The second uploaded its untouched occurrence. All three devices ended with $10, uncleared and an empty memo. The ordinary automatic due-posting entry point also erased a later clear and memo. Importing the same OFX row twice left one transaction but lost the first device's later memo. The second device reported an applied edit and an empty queue.

[Schedules](../../../../crates/urbudget-core/src/schedules.rs#L369) and [bank imports](../../../../crates/urbudget-core/src/bank_import.rs#L1677) deliberately generate stable IDs. The [writer](../../../../crates/urbudget-core/src/ordered_edits/actions/writer.rs#L231) treats a row absent on the originating device as an insertion. [Replay](../../../../crates/urbudget-core/src/ordered_edits/actions.rs#L1043) passes it to a [collection upsert](../../../../crates/urbudget-core/src/patch.rs#L126) that replaces a row already present on the receiving device. The receipts correctly identify two separate saves. Neither instructed the engine to replace the first user's correction.

**Required change.** Represent creation and replacement separately. Creating an existing occurrence or bank-source identity must preserve its existing row and field ownership. Subsequent explicit field writes still apply in server order. Preserve distinct IDs for two genuinely separate purchases. Test duplicate creation followed by correction, deletion and Undo in both orders.

### 2. Replacing categories can double or lose assigned money

[Same source](../../../../web/scripts/sync-v2-structural.mjs#L160) · [Two sources](../../../../web/scripts/sync-v2-structural.mjs#L176) · [Concurrent contribution](../../../../web/scripts/sync-v2-structural.mjs#L368)

| Concurrent edits | Observed final allocation | Expected invariant |
| --- | --- | --- |
| Two devices move one $120 category to two different destinations | $120 at each destination | The one source contributes $120 total |
| Two different categories with $120 and $70 move into one empty destination | $70 total | Both contributions survive, totaling $190 |
| A $25 move into the destination commits before the $120 category replacement | $120 total | $145 total, as in the opposite order |

These are category allocations. The tests did not show changes to bank balances. The [replacement workflow](../../../../crates/urbudget-core/src/category_replace.rs#L361) [adds and removes locally](../../../../crates/urbudget-core/src/workflows.rs#L82). The [command writer](../../../../crates/urbudget-core/src/commands.rs#L696) captures the resulting balances. The receiving engine cannot tell which source created the increment or whether that source has already moved.

**Required change.** Give category replacement a single engine operation with a source identity, destination and source-consumption precondition. Apply the contribution exactly once to the destination in server order. Keep affected references and history together. A stale second replacement cannot spend the same source again. Test both orders and repeated delivery, including Undo. Keep ordinary direct assignments as last-arriving sets.

### 3. Two valid transfer edits can block all subsequent uploads on one budget

[Both orders and an unrelated later purchase](../../../../web/scripts/sync-v2-structural.mjs#L313)

One device converted a purchase to a whole transfer. Another made it a split purchase with a transfer line. Both local edits succeeded. In either order the second device reported “A split transfer must connect two different accounts.” After repeated sync attempts it still had two queued edits and a dirty budget. The observer never received the subsequent unrelated purchase.

The [posting writer](../../../../crates/urbudget-core/src/ordered_edits/actions.rs#L191) and [field application](../../../../crates/urbudget-core/src/ordered_edits/actions.rs#L464) allow a whole-transfer endpoint to coexist with a split-transfer line. [Validation](../../../../crates/urbudget-core/src/domain.rs#L347) correctly rejects that combination. The error escapes [page replay](../../../../crates/urbudget-core/src/ordered_edits/actions.rs#L772) during [pending projection](../../../../crates/urbudget-core/src/ordered_edits.rs#L818), before a valid prefix can be acknowledged. Repeating the same work reproduces the same failure.

**Required change.** Model transaction form as one mutually exclusive choice. A conversion must atomically change the form, endpoints, dependent statuses and required split structure. Preserve independent fields. Keep keyed split edits when both writers retain the same form. Resolve competing valid conversions by server order and keep invalid or unrecognized data protected. Do not turn validation failures into silent drops.

### 4. Recovery loses the original operations

[Failed save and actual restore](../../../../web/scripts/sync-v2-structural.mjs#L443) · [Recovered money move](../../../../web/scripts/sync-v2-structural.mjs#L505) · [Raw patch](../../../../web/scripts/sync-v2-structural.mjs#L253)

A synthetic SQLite trigger failed a local commit before the metadata update. The test removed the trigger, verified the draft matched the current revision, invoked `restore_recovery` and verified the restored purchase was present before sync. After a peer removed the assignment target, that unrelated purchase disappeared. The local receipt reported a retired funding target. The original request was retained locally, but the purchase was absent from the shared ledger.

With $100 assigned, one device moved $20 out and another moved $30 out. The origin should retain $50. Normal delivery did. Recovering the second move left $70 at the origin while both destinations still received their money. The discrepancy was $20.

[Recovery storage](../../../../crates/urbudget-core/src/store.rs#L2533) saves the net patch. [Restore](../../../../crates/urbudget-services/src/edit_history.rs#L170) reconstructs one patch. The [patch adapter](../../../../crates/urbudget-core/src/commands.rs#L755) turns all assignment upserts into absolute sets. Its [separation rule](../../../../crates/urbudget-core/src/ordered_edits/actions/writer.rs#L127) sees edits to existing transactions, while inserts remain in a different collection. The original relative operation and dependencies are gone.

**Required change.** Persist the resolved operations and identity alongside the recoverable view, before a failed commit can lose them. Verify the base revision on restore and reuse the same verified journal path. Keep a clearly bounded reader for older patch-only drafts. Never infer whether an amount was a move from a balance difference.

### 5. Schedule progress can move backwards

[Shorter catch-up after a longer one](../../../../web/scripts/sync-v2-structural.mjs#L69)

One client posted October and November. Another had independently posted only October. After the shorter run arrived last, both transactions existed but the next scheduled date was November 10, already posted, instead of December 10. This test showed a stale due date. It did not establish that the app would charge twice.

The [posting loop](../../../../crates/urbudget-core/src/schedules.rs#L495) checks occurrence IDs locally and writes the next date as an ordinary value. Record the occurrence and advance the schedule as one operation, conditional on the schedule version and covered dates. Replaying an older range should be idempotent. A deliberate user reschedule remains a separate explicit edit.

### 6. A manual clear depends on the form used

[Paired tests](../../../../web/scripts/sync-v2-structural.mjs#L533)

Two devices each removed a different line from a two-line transaction. Keeping the last valid line is expected. Both tests requested the same memo and explicit manual clear on the same account. Both locally saved the same amount, memo and status. In one transaction command the memo survived and the clear vanished. A separate status command in the same save preserved both. This is distinct from the identical-write Undo fix.

The [command writer](../../../../crates/urbudget-core/src/ordered_edits/actions/writer.rs#L141) separates memo and payee when splits change. Other fields remain inside the [structural guard](../../../../crates/urbudget-core/src/ordered_edits/actions.rs#L817). Define dependencies once in the engine. A manual clear belongs to its account leg and generation. A reconciliation carries its own amount and date requirements. Equivalent host submissions should produce equivalent operations.

## Assessment of the five improvements

| Improvement | Assessment | Remaining work |
| --- | --- | --- |
| Save, operation and page boundaries | Works for ordinary multi-step saves. Partial for grouped commands and recovery. | Define dependencies where the command is resolved, before the writer sees rows. |
| Explicit writing | Partial. Direct funding sets and moves are explicit. Generated transactions and replacements still become [row differences](../../../../crates/urbudget-core/src/patch.rs#L215). | Represent creation, category replacement, schedule advancement and transaction conversion directly. |
| One execution result | Improved. Accepted identical writes now update [ownership](../../../../crates/urbudget-core/src/ordered_edits/actions.rs#L719). [Effects still start as a clone](../../../../crates/urbudget-core/src/ordered_edits/actions.rs#L795) of the input. | Make the engine return actual writes and skip reasons, including structural side effects. Use those for persistence, Undo, writer IDs and diagnostics. |
| Transport dependency boundary | Sound for the [extracted crate](../../../../crates/urbudget-sync-transport/src/lib.rs). No budget dependency appeared in any of five target graphs. | Keep the [service adapter](../../../../crates/urbudget-services/src/cloud/v2/read.rs) responsible for keys and checkpoints. Do not add financial rules to WebSockets or the Worker. |
| Generated and fault tests | Existing tests passed. The generated histories cover a narrow set of field edits. All clients can agree on a bad value. | Add independent assertions for amounts, identities, schedule progress, operation equivalence and successful publication after a conflict. |

## Recommended sequence

1. Keep production flags unchanged. Preserve the new cases as failing regression tests. Treat the three clients agreeing, correct financial values, and the next unrelated edit reaching its peers as separate assertions.
2. Fix the operation vocabulary in the shared engine. Use one implementation for local execution and replay. Keep a single receipt and Undo boundary per save. Resolve concurrent writes automatically by server order within the appropriate operation.
3. Carry those exact operations through recovery. Version any changed replay semantics. Never reinterpret an already accepted historical page using new rules. Exercise old journal upgrades and interrupted requests across a checkpoint.
4. Require all cases to pass across the four modes, including the existing live reconnect and receipt suites. Then run native Windows and Linux CI, physical-device background tests and staged mixed-version upgrades before enabling real-time sync. Changing notification cadence can reduce the exposure window but cannot correct an already queued stale edit.
