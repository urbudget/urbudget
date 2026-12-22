# What must pass before rollout

[Design and implementation order](README.md) · [Existing review cases](../2026-12-21-sync-architecture-audit/recheck/cases.mjs) · [Previous observations and runner commands](../2026-12-21-sync-architecture-audit/recheck/README.md)

This is the proposed acceptance contract. It records no new platform passes. The standalone SQLite regression was rerun during planning. The unrelated peer control passed and the competing move failed. Preserve its fault sequence as a real Store test when the API changes. Replace assertions about the old inverse representation with assertions about the queued target, the frozen identity and the final money.

## Gate A. The review cases have exact answers

Promote all 19 cases into CI. Each valid sequence must converge on three independent stores, including a fresh observer. Assert the actual records, financial results, movement history, guards, receipts and causes. Retry delivery, restart and publish a distinct purchase afterward. Verify it reaches the observer once. A clean queue alone is insufficient.

| Existing fixture | Required result |
| --- | --- |
| `freeze-move` | Dining $80, Coffee $20, Food $0. Only A's move remains effective. |
| `freeze-move-same` | Dining $80, Food $20. Identical endpoints must not erase A's move. |
| `freeze-memo` | Memo A survives. The obsolete empty value never returns. |
| `freeze-replace` | Proposed policy. With a definitive rejection and isolated pair, Dining $80, Food $20 and Coffee $0. No surviving replacement or duplicate history. |
| `redo-move` | Proposed policy. Redo after withdrawal produces Dining $70, Coffee $20 and Food $10 under a fresh save ID. |
| `boundary-false` | Source change first. Keep the valid tracking purchase and original required spending lines. Record the incompatible conversion as superseded. |
| `boundary-true` | Conversion first. Keep the valid checking-to-card transfer. The incompatible source-only change cannot produce an uncategorized crossing. |
| `card-false` | Removal first. Preserve the independent purchase, its card and exactly one valid payment link. Restore no historical funding. |
| `card-true` | Purchase first. Protect the referenced account and payment category from removal. One purchase survives. |
| `retired` | Offline purchase retains its category. Dining has zero old funding and Food retains the transferred $100. |
| `equal-set` | B's explicit $100 set wins after A's $70. B owns the cell and the effective movement is +$30. |
| `equal-zero` | Both cells are zero after A's $12 sets. Verify both explicit decisions and owners, including a physically absent zero. |
| `set-history` | Final $120 with deltas +$30 and −$10 in accepted order. Verify exact entries and IDs, beyond checking their sum. |
| `trace-parent` | Replacement moves $85, names the original assignment writer and records the affected owners without exposing values in diagnostics. |
| `trace` | Replacement changes the dinner split, marks the transaction affected and reports the actual prior writer. |
| `noop-control` | Memo A survives the other device's explicit clear. No implicit status, memo or amount write. |
| `relative-control` | Both moves execute. Dining $70, Coffee $20, Food $10. |
| `undo-control` | Keep B's memo and restore the earlier payee. Only the eligible group is reversed. |
| `retry-control` | A drop before commit without competition returns Dining to $100 and Food to zero once. Test a genuinely lost successful response separately. |

Run the existing delivery matrix before migration. For the promoted format run both sparse pages and complete checkpoints with notifications on and off. Repeat across a checkpoint boundary, with changing page sizes, and from a client that missed every notification. Keep old snapshot fixtures as upgrade inputs. Never downgrade a converted stream to make the test matrix pass.

## Gate B. Correctness under interruption

Extend [the independent model](../../../crates/urbudget-core/tests/atomic_operations.rs) with a small reference ledger, identities, generations and writers. Compute expected amounts with simple independent arithmetic and explicit transition tables. Do not call the production executor or use serialized production effects as the oracle.

- Enumerate legal orders with two writers, a fresh observer, a competing write, an Undo and a Redo. Include a shared source, shared destination, identical endpoints, equal sets, ABA changes, unaffected fields, re-entry of deleted IDs and a transfer conversion. Use an additional writer in longer seeded randomized histories. Print a minimized failure sequence, seed, cut points and accepted order.
- Inject process death before and after local commit, freeze, prepare, blob upload, server commit, acknowledgement, gap fetch, projection and checkpoint rotation. Reopen the actual SQLite file. Include disk-full and cancellation during a save. No partial rows, orphan receipts, lost pending Undo, stale owners or phantom history.
- Crash between every budget-file and catalog step. Restart with a budget freeze without a catalog slot, a reserved slot before sending, a durable catalog receipt awaiting budget acknowledgement and a completed budget awaiting slot release. Queue a second budget on the same installation throughout. It must advance once the uncertain sequence resolves. Never send two different requests in one slot.
- Hold acceptance uncertain while a suffix grows. Cover competing commit before rejection, accepted response lost, same ID restored on another installation, duplicate receipt, mismatched proof, expired lease, gap beyond compaction, interrupted upgrade and a stale account or incarnation. A timeout must never create a new action or allow an unsafe withdrawal.
- Make B's move commit and drop the response. An unrelated A edit permits exact Undo. If A then writes a guarded cell, even to its current value, preserve the entire move and report the later owner. Test deletion after a new reference, two consecutive Undos and Redos and more than one history or trace retention window.
- Assert after **each** transition that the confirmed prefix is contiguous, frozen bytes are immutable, projected rows equal the confirmed base plus each pending action exactly once and no acknowledged save is re-executed. Check receipt identity and ordinal, effective owners, reversal eligibility and movement IDs. Duplicate receive cannot enqueue a save.
- Verify each supported valid concurrent combination either applies or has an explicit domain reason. Exercise maximum supported money, row counts, oversized batches, missing or removed dependencies and generation changes. Corrupt, contradictory or future-format input cannot advance a cursor, install partial results or retire queued work.
- Use [the actual Worker limits](../../../web/src/sync-v2/protocol.ts). Exercise 511, 512 and 513 published saves, checking order and individual receipts across the split. Exercise the 50 MiB encrypted payload boundary, staging and retained history quotas, and rotation around versions 31–33. Distinguish a transient quota refusal from an intrinsically undeliverable action. Confirm the size of the complete checkpoint, including owners, before accepting a change that could make future rotation impossible.
- Install a checkpoint on one client and replay the same saves as deltas on another. Use a newer reader build without the old authoring handler. Compare state, writer evidence and future behavior by issuing the same next edit on both. A cold restore must need no original device.

## Gate C. The Rust engine agrees with independent expectations

1. For each writer and nested variant test omitted, explicit equal, changed, removed, stale and repeated inputs where meaningful. Compare preview, local-only save, linked save, pending re-execution, received page, checkpoint, reopen and a fresh calculation. Check expected affected identities as well as untouched fields and opaque metadata. Include one generated writer and fast writer per relevant family.
2. Require independently worked fixtures for cash spending, covered and uncovered credit, repayments, positive card balances, split transfers, tracking boundaries, reimbursements, reconciliation, linked loans, recurring occurrences, imports, split identity and future assignments. Two identical manual purchases must both count. Reprocessing a single provider occurrence cannot double it.
3. Verify rollovers, target changes by effective month, dated and recurring targets, month-end dates, past edits affecting future balances, overassignment, negative availability and day-sensitive calculations. Compare working versus cleared totals, payment reserves, selected-month versus history presentation and Ready to Assign using the intended context. Verify exact cents and bounds. Keep [documented external parity limits](../../RUST-ENGINE.md#not-yet-verified-against-ynab) explicit. This release does not redefine the accounting model.
4. Exercise mixed saves with one protected field, overlapping groups, an edge created earlier in the same save and a failed linked group. The journal, local rows, light UI patch, projected totals, private reversal and redacted trace must all describe the same execution. When provisional effects change, check that no old movement, cache entry or Undo survives as accepted.
5. Use [financial integrity CI](../../../.github/workflows/financial-integrity.yml) and [protocol CI](../../../.github/workflows/sync-v2.yml) on the same commit. Include regression tests that deliberately remove a dependency, drop an equal set, restore an old inverse or omit a previous writer. Each injected defect must be detected by a specific assertion.

## Gate D. Native applications and release evidence

| Surface | Required proof |
| --- | --- |
| macOS, Windows and Linux desktop | Run native Rust and Tauri tests plus the actual desktop service adapter. Exercise window races and reopen. Cross-compilation alone leaves this gate open. |
| Android | JNI, Kotlin, cold start before localization, lifecycle, background and foreground races, native library packaging, physical sleep and reconnect. |
| iPhone and iPad | Swift and Rust bridge, app and supported widget or extension writes, background suspension, cancellation, relaunch and reconnect on actual devices. |
| Worker and transport | Existing protocol, sockets and privacy suites, actual receipt lookup through rotation, old clients, stale leases, mixed versions, restore, publication pause and resume. |
| Cross-platform | A desktop and phone alternate as sender, observer and offline writer with another independent device. Verify automatic catch-up after network loss with no conflict prompt. |

For every native adapter test object, Boolean true and false, null, structured failure, stale token and a successful commit followed by a lost or undecodable reply. Include a write, reload, receipt, peer refresh, Undo, Redo, account switch and unrelated purchase. Retry the identical interrupted request and prove exactly one purchase. Exercise the public host path even when [direct dispatch QA](../../../crates/urbudget-services/examples/sync_qa.rs) passes.

Measure cold open, a status edit, a typical save, a large replacement, the largest supported import, checkpoint size, peak memory, recovery storage, catch-up and pruning against pinned release-build baselines on desktop and a low-memory phone. Repeat with 1, 1,000 and 10,000 queued saves. No full queue replay per ordinary append, full ledger scan for one status change, unbounded history growth or accepted save too large to deliver. Establish device-specific budgets from the baseline before implementation and record deviations.

Use disposable staging budgets for old clean, old dirty, unknown frozen, offline old writer returning after promotion, legacy pending Undo, failed migration, compacted, restored and newly linked states. Verify backup readability and queue conservation through interruptions. Check that rollback pauses new publication while receipts remain recoverable. Unexplained missing saves, incorrect totals, partial groups, duplicate effects, ordinary unprovable reversals, a supported valid edit stalling later work or a native host misreporting commitment block activation.

Produce one result sheet per candidate with source revision, exact app and Worker artifacts, protocol and schema versions, environment, test counts, skipped checks, random seeds, redacted failure traces, performance numbers and migration results. Mark each gate pass, fail or untested. Only a fully verified candidate proceeds to a separate production decision.
