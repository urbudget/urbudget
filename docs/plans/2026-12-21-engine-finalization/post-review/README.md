# Production readiness review of automatic sync

21 December 2026 · [Architecture](../README.md) · [Release gates](../acceptance.md) · [Prior run](../results.md)

**Hold the production rollout.** The shared Rust engine can turn two valid edits into an unintended result before delivery. The order, receipts and notifications can all be correct. An empty queue and three identical budgets are insufficient evidence of correctness.

> This is the original review, preserved as the pre-fix baseline. See [the implementation and verification results](remediation.md) for the current behavior and release limits.

## Assessment of the five phases

| Phase | Verdict | What the review established |
| --- | --- | --- |
| 1. Baseline and regressions | Partial | The maintained 21 cases passed in each of four local configurations. The source digests match the prior candidate. The original pre-change performance baseline is incomplete. This is a working tree, not a signed release. |
| 2. Funding and Undo | Incomplete | The original disconnection, accepted response loss, two moves, and assignment history tests passed. Published replacement Undo loses movement history. Reachable reversal evidence can expire. |
| 3. All writers | Blocked | Typed command names still lead to [the same patch reconstruction](../../../../crates/urbudget-core/src/ordered_edits/actions/writer.rs#L211). Bank identity, transfer routes, posting lifetimes, incoming status and settings each have reproducible counterexamples. |
| 4. Delivery and hosts | Partial | Reviewed the [commit fence](../../../../web/src/sync-v2/repository.ts#L139), [migration](../../../../web/migrations/0024_sync_effects.sql), [sender](../../../../crates/urbudget-services/src/cloud/v2.rs#L2239) and [receiver](../../../../crates/urbudget-services/src/cloud/v2/read.rs#L71). Valid pages and ordinary request retries passed. The receiver accepts inconsistent ownership from a defective producer. A committed retry after another edit still asks for a reload. |
| 5. Retirement and qualification | Open | There are still patch-based fallbacks on the author and history paths. Bulk publication repeatedly copies and compares a ledger. Native release, old-client migration and rollback evidence remains incomplete. |

## Reproduced failures

These cases use three separate Rust service processes, synthetic data, independent SQLite files, a local Worker and controlled upload order. Each ordinary state assertion follows convergence and verification of clean queues. The tests exercise the shared host API, not taps on a physical device. The receiver fault injection and timing test are separate.

### 1. High risk. A bank feed loses its identity

- `bank-link` starts with no links. Two devices each choose a different account for the same feed. Both accounts end up linked. The ordinary [link command](../../../../crates/urbudget-core/src/budget_settings.rs#L101) removes the previous link first.
- `relink` replaces the feed on A and unlinks the old feed on B. The replacement disappears.
- `flip-feed` replaces the feed on A and changes the old feed's sign convention on B. The replacement acquires `flipSigns=true`. The [importer](../../../../crates/urbudget-services/src/simplefin.rs#L639) negates amounts using that value and [iterates every linked account](../../../../crates/urbudget-services/src/simplefin.rs#L677). The invalid links and sign setting were observed. No live bank data was fetched or posted.

[Desktop](../../../../desktop/src/BankSync.tsx#L27), [Apple](../../../../ios/UrBudget/Screens/Imports/BankConnectionsView.swift#L702) and [Android](../../../../android/app/src/main/java/app/urbudget/nativeapp/ui/BankConnectionsScreen.kt#L242) use these commands. Record a link as one relationship with a bank ID and an account ID. Resolve exclusivity on the accepted parent, atomically. Scope option changes and unlinks to the relationship that was selected. Never inherit provider-specific options from a different relationship.

### 2. High risk. A transfer changes an endpoint the later writer did not edit

In `route-false`, start with Checking → Card. A changes only the destination to Third. B changes only the source to Third and writes a memo. The two endpoint choices would make Third → Third. Instead of preserving Checking → Third, the [collision branch](../../../../crates/urbudget-core/src/ordered_edits/actions.rs#L701) substitutes B's stale destination, producing Third → Card. In `route-true` the other order changes the opposite endpoint. The memo survives both orders.

A source edit cannot authorize a destination write. Check the complete proposed route before committing any leg. Supersede the incompatible route group, preserve the last valid posting and apply the independent memo. Add checks on both accounts' totals, status and bank evidence.

### 3. High risk when a transaction ID is reused. Old edits can affect its replacement

A deletes a transaction, publishes the deletion, then deliberately creates a different $82 purchase under the same ID. B has an older copy. A memo from B lands on the replacement in `new-generation`. A bulk deletion from B removes the replacement in `replaced-delete`. The amount and split control `replaced-amount` passed. These tests require explicit ID reuse. They do not demonstrate a collision between two normally generated purchase IDs.

The [known-deletion check](../../../../crates/urbudget-core/src/ordered_edits/actions/structural.rs#L132) protects creation. The [update lookup](../../../../crates/urbudget-core/src/ordered_edits/actions.rs#L1127) finds the current row by ID. Bind updates and deletes to the creation they observed, persist that identity in checkpoints and require an exact match. Keep intentional restoration distinct from a new purchase.

### 4. High risk. A bulk clear silently skips an incoming transfer

In [the mixed selection test](register.mjs) the receiving account shows a cleared incoming transfer and an uncleared purchase. A unclears the transfer. B, offline, marks both cleared, exactly as the [register shortcut](../../../../desktop/src/Register.tsx#L1287) does. B sees both cleared before publishing second. After sync the incoming transfer is uncleared. The same scenario on the source account passes.

[Workflow execution](../../../../crates/urbudget-core/src/workflows.rs#L1022) handles outgoing, incoming and split legs. [Explicit status capture](../../../../crates/urbudget-core/src/commands.rs#L816) filters by source account. A changed value can survive through a patch. A repeated manual decision with no row difference disappears. Record every actually targeted leg and generation, including equal decisions. Keep locks and evidence attached to the leg. Test the split-leg variant independently.

### 5. High risk at the retention boundary. Undo loses its original guard

`reachable-1`, `reachable-99` and `reachable-100` publish a memo and then publish that same explicit memo again 1, 99 or 100 times. Equal saves own the value and leave the original Undo available. With 1 or 99 repeats, Undo preserves the protected memo. At 100 repeats, it clears it. The difference is the number of receipts.

The [history stack](../../../../crates/urbudget-services/src/edit_history.rs#L113) counts changed edits. The [evidence table](../../../../crates/urbudget-core/src/ordered_edits.rs#L413) discards by revision count. [Missing history](../../../../crates/urbudget-core/src/ordered_edits.rs#L461) can then [fall back to the caller's inverse](../../../../crates/urbudget-core/src/store.rs#L1918) and [capture a guard from the current owners](../../../../crates/urbudget-core/src/ordered_edits.rs#L376). Pin evidence by live references and release it with its last reference. Missing proof on a linked budget must never authorize an inverse. The published two-Undo and two-Redo control passed.

### 6. Medium risk. Undo erases a published category movement

`reverse-replacement` funds Dining with $100, replaces Dining with Food, publishes, and undoes the replacement. Dining gets its $100 back. Food's history contains neither the accepted +$100 nor the compensating −$100. The test checks the original entry existed before Undo.

[Replacement](../../../../crates/urbudget-core/src/ordered_edits/actions.rs#L1091) records [monthly changes](../../../../crates/urbudget-core/src/workflows.rs#L104) outside the [funding-specific reversal path](../../../../crates/urbudget-core/src/ordered_edits/actions.rs#L972). Emit immutable movement entries for all executed assignment changes through one recorder. Compensate each month from actual changes on accepted Undo, while preserving withdrawal for unpublished work.

### 7. Medium risk. Settings can be lost or form an invalid combination

`flag-create`, `flag-clear` and `flag-equal` respectively lose another colour on first creation, erase a concurrent colour on last removal and drop a repeated explicit label. `separator` starts with a decimal point and a grouping space. A sets the decimal mark to comma and B sets grouping to comma. Both valid local edits produce two commas, a combination [the form rejects](../../../../crates/urbudget-core/src/budget_settings.rs#L57).

[Header capture](../../../../crates/urbudget-core/src/commands.rs#L846) declares name, currency and date format. [Object comparison](../../../../crates/urbudget-core/src/ordered_edits.rs#L96) can replace or delete a whole optional map. Address labels by colour even across first and last entries. Check decimal and group separators together, while keeping symbol and unrelated labels independent.

### 8. Recovery gap. A committed retry still surfaces a reload error

`replay-newer` sends a keyed purchase, repeats it immediately, writes a memo and retries the purchase with the same request ID. The immediate retry returns the receipt. The later retry returns `ALREADY_COMMITTED` asking for a reload. The purchase exists exactly once and the memo survives. This is a recovery and presentation gap, with no demonstrated duplicate or data loss.

The [store](../../../../crates/urbudget-core/src/store.rs#L1205) rightly prevents replaying an obsolete patch. The checked [desktop](../../../../desktop/src/engineCall.ts#L31), [Swift](../../../../ios/UrBudget/Core/NativeCore.swift#L62) and [Kotlin](../../../../android/app/src/main/java/app/urbudget/nativeapp/NativeServices.kt#L197) paths do not explicitly reconcile this result. Return or handle a committed result that triggers an automatic reload of the current budget. Never retry the purchase as a new command. Verify the UI state under a forced interleaving on each host. The service response was reproduced, the physical UI interleaving was not.

## Separate receiver and scale checks

**Receiver validation.** The [standalone Rust test](cases.rs) deliberately drops a memo's ownership entry from a decoded effect. The [receiver](../../../../crates/urbudget-core/src/ordered_edits/effects.rs#L112) installs the changed memo with the old owner. An older Undo then erases the newer memo. The unchanged control protects it. This requires an inconsistent producer or a defect before sealing. It does not show network tampering, and the ordinary sender did not emit this bad page in the tests. Derive ownership from the typed operations, including explicit equal writes, or require checked correspondence between the actual targets and declared owners before installing a page.

**Bulk cost.** Optimized ARM64 Mac, synthetic two-split postings, one bulk memo save. Each sample is from a single run after the other suites finished, with no network or encryption in the measurement. A separate run under load took 4.71 seconds for the largest resolution. These are diagnostics, not phone estimates or a regression against a historical baseline.

| Ledger rows | Selected | Local edit | Resolve and verify publication |
| ---: | ---: | ---: | ---: |
| 1,000 | 1 | 4.6 ms | 0.92 ms |
| 1,000 | 1,000 | 45.8 ms | 242 ms |
| 2,000 | 2,000 | 132 ms | 909 ms |
| 4,000 | 4,000 | 430 ms | 3,665 ms |

[Bulk authoring](../../../../crates/urbudget-core/src/ordered_edits/actions/writer.rs#L412) creates one group per memo. [Execution](../../../../crates/urbudget-core/src/ordered_edits/actions.rs#L946) clones the budget per group and computes a patch for the inverse. [Effect capture](../../../../crates/urbudget-core/src/ordered_edits/effects.rs#L78) computes another. Record touched rows once and use an index through the page. Retain independent groups and verify the result once at the end. Measure memory and delivery on low-memory phones before release.

## What should change first

1. Keep the Worker responsible for ordering, receipts, conditional publication and notifications. Keep calculations in Rust. No financial conflict review or new sync prompt is needed.
2. At the Rust command boundary require explicit targets, observed identities and group dependencies. The engine must distinguish an omitted field from an equal decision, a relationship from its options, and a new row from a prior lifetime of its ID. Remove the generic before/after fallback for these writers. Add tests for mixed selections and creation or removal of the first or last key.
3. Have one execution record actual writes, previous owners and movement deltas. Derive the forward page, Undo, diagnostic event and local patch from that record. Retain evidence while reachable. Supersede a group only for a defined stale prerequisite. Reject malformed executions before they advance the cursor.
4. Move the reproductions into blocking tests. Run them against release binaries and verify the final expected ledger, history, owner map and queue, including stale-client migration, process death and rollback. More frequent delivery can reduce the time devices disagree. It cannot restore information omitted at authoring.

## Evidence and scope

Local working tree based on `fd2641fd7ecf`, Node 24.14.1, Cargo 1.99.0. The Rust, Worker, host source, QA client and Apple simulator library hashes match [the previous snapshot](../results.md). The rebuilt Android QA APK SHA-256 was `46d8b63edf738560bee34c595e6b6da0540dc3ffd21d4717c728a3a72d7d0f57`. The working tree contains other uncommitted work. Production remained untouched.

| Fresh review run | Outcome |
| --- | --- |
| macOS ARM64 Rust workspace | 2,133 passed, 6 ignored |
| Linux ARM64 offline container | 1,425 passed, 4 ignored across the core library and four selected integration suites |
| Windows MSVC and Linux GNU x86-64 | Core and test targets passed type checks only |
| Desktop | 1,788 UI passed, 1 skipped. All 5 macOS Tauri tests passed |
| iPhone and iPad simulators | 689 tests each, 2 skipped per run, no failures |
| Android | 876 unit tests passed. The isolated emulator lifecycle and reconnect test passed |
| Worker and live service | TypeScript check and 470 tests passed. Local workerd migration and fences passed. All 15 WebSocket scenarios passed |
| Maintained execution scenarios | 21 passed per configuration, 84 passes |
| [New scenarios](cases.mjs) | Same 6 passes and 15 failures in each of the four configurations. A failing scenario is not a distinct bug count |
| [Mixed selection](register.mjs) | Source control passed, incoming transfer failed on the default local Worker |
| [Rust probes](cases.rs) | Bulk values passed, injected missing ownership failed |

The four configurations use the local action and effects capabilities with live notifications enabled and disabled, then the compatibility snapshot path with notifications enabled and disabled. The new cases deliberately sequence wakeups. They do not measure WebSocket latency. The separate WebSocket suite includes automatic delivery, lost responses, reconnect and concurrent writes.

Not exercised here were the Windows or Linux desktop apps, physical mobile suspend and reconnect, real cross-platform handoff between release builds, exhaustive process termination at each durable handoff, old-client staging conversion and rollback. Neither a signed release nor a production rollout was attempted.

## Reproduce from the repository root

The commands below now run the maintained Worker scenarios and Rust integration tests. They require the installed web dependencies, a Node version with module hooks and the local Rust toolchain. The original failure counts above refer to the pre-fix build.

```sh
p=docs/plans/2026-12-21-engine-finalization/post-review
cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa
node "$p/run.mjs"
node "$p/run.mjs" --live-off
node "$p/run.mjs" --snapshot-live
node "$p/run.mjs" --compat
node "$p/run.mjs" --mixed-register
node "$p/run.mjs" --only route-false,route-true
sh "$p/check.sh"
sh "$p/check.sh" bulk_cost
```
