# Stage 6.7 · Incremental publication and confirmed state

**Implementation plan · 23 December 2026** · [6.7A and 6.7B local results](stage-6.7ab.md) · [Code review and measurements](stage-6.7-review.md) · [Stage 6.6 baseline](stage-6.6.md) · [Protocol rules](architecture.md)

**Decision.** Start with 6.7A and 6.7B. Keep the current file format and delivery protocol through both. Decide whether to proceed with durable changes after measuring their remaining benefit. The first eligible edit is a single memo on an existing private transaction in an open budget. Shared editing is the final extension. Stages A and B are complete locally. The limited publisher remains test-only. The [pre-6.7C qualification](stage-6.7-qualification.md) showed why conversion must wait for a warm, verified reader and a way to invalidate old connections. [Stage C](stage-6.7c.md) adds the reader and tests both history directions locally. Its writer and converter remain confined to core tests. App conversion stays disabled. [Stage D](stage-6.7d.md) connects delivery in disposable tests. [Stage E](stage-6.7e.md) qualifies additional single-row operations and a stable shared audience locally. Conversion and release remain separate decisions.

Success means a repeated small edit can go from a verified parent through a confirmed receipt with memory and database writes bounded by the touched records and evidence. Cold reads, periodic checkpoints, recovery and complex edits may still use the whole ledger. Measure CPU separately. A scan of existing rows can allocate little and still take linear time.

| Stage | Deliverable | Risk | Storage change |
| --- | --- | --- | --- |
| A | Baseline, remove one redundant load, test safe reuse of totals | Low to moderate | None |
| B | Compare a private memo calculation with the existing publisher without sending it | Low while isolated | None |
| C | Dual readers, history verification, reversible migration on test copies | High | Local, gated |
| D | Conditional writer, versioned freeze, receipt and recovery | High | Local, gated |
| E | Additional operations and shared visibility | High, especially privacy | Uses C and D |

## 1. State ownership

| State | Authority | Invariant |
| --- | --- | --- |
| Confirmed | The budget file's verified server state and writer history | Advances through a contiguous authenticated receive or a verified adjacent receipt. A gap preserves the current parent. |
| Local | Financial rows, personal record and ordered `sync_authored` entries | May be ahead of confirmed. The saved register is the local projection. A draft remains a draft. |
| Prepared | One immutable `sync_upload_v2` request and associated execution | Binds the confirmed parent, exact prefix, candidate changes, original outcomes, undo evidence and encrypted request. Later edits cannot change it. |
| Delivery | Existing account slot in the library database | Resolves the same operation and sequence across interruption. Financial confirmation and library completion are separate commits. |
| Derived | Open cache, summaries, positions, writer lookups and validation evidence | Can be discarded. Never repairs or advances durable state on its own. |

**Example.** Server version 40 confirms memo `old`. The user saves `A` at local revision 21 and the app freezes the upload. The user saves `B` at 22 before the reply. Acceptance at 41 must leave confirmed `A`, visible `B`, just revision 22 queued and dirty set. The UI token must still describe the saved projection. A receipt at 43 requires fetching the gap. Rejection leaves confirmed `old` and both saves eligible for reconciliation. In every case a repeated identical receipt is harmless.

## 2. Interfaces and proof of correctness

Use one Rust implementation for desktop and mobile. The names below describe proposed internal interfaces. No new UI command, server endpoint, encryption scheme, manifest, receipt or sync protocol is required.

* **Confirmed state access** in [sync_storage](../../../crates/urbudget-core/src/sync_storage.rs). Expose a cheap routing header, a verified parent for publication, full materialization, conditional append and checkpoint replacement. Route binding reads, writer selection, gap checks, notices, activation, lifecycle and recovery through this boundary. A routing header only selects work.
* **Publication input** in [Store](../../../crates/urbudget-core/src/store.rs). Capture the exact revision cut, ordered actions and parent proof together. The proof binds database and connection generation, identity, account, incarnation, key generation, catalog epoch, confirmed version, acknowledged revision, schema, local token, cache generation, SQLite data version and same-connection change count. Include access and personal stamps when shared. Recheck the current lifecycle, installation, holds and delivery eligibility before freezing. Never retain a database lock across network I/O.
* **Resolved publication** in [ordered edits](../../../crates/urbudget-core/src/ordered_edits/effects.rs). Support either the existing full result or a verified change with exact before and after rows, ordered writer mutations, effects page, original decisions and reversals, size evidence and resulting usage. Both use the same ordered execution, receipt verifier and history machinery. The local representation and recipient-visible page are separate outputs.
* **Encoding and delivery** in [services](../../../crates/urbudget-services/src/cloud/v2.rs). Pass the verified name and currency needed by `seal_page` with the page and size proof. Retain [full encoding](../../../crates/urbudget-services/src/cloud/v2/publish.rs) for checkpoints and uncertain sizes. New code cannot bypass access, personal publication, lifecycle, backoff or receipt recovery.

### What the fast path must prove

1. Establish a verified clean parent once using the current full comparison. Reuse the open persisted budget for untouched records. Before a qualifying local edit commits, capture the old row, its position and writer dependencies. Publish that before-image into the cache only after SQLite commits. Invalidate on a failed write or unexpected intervening change. Never infer confirmed data by reversing arbitrary visible edits.
2. Initially admit one current-format, single-operation memo assignment on a previously confirmed row. Require an unchanged identity, schema, row lifetime, order and visibility. Check the actual decoded action and all guards, including equal-value writes. Exclude Undo, Redo, mixed or partial batches, re-created rows, side effects, drafts, migration, pending operations, personal changes and gaps. Eligibility is determined by the operation and its dependencies, independently of which screen sent it.
3. Derive the read and write sets **before** executing. Reuse the existing operation interpreter and [writer rules](../../../crates/urbudget-core/src/ordered_edits/actions/owners.rs). Resolve inherited writers, lifetime guards and any descendants displaced by an ancestor write. Missing dependencies must produce a full fallback. Passing a truncated budget to a general operation that can inspect other rows is unsafe.
4. Independently replay the emitted effects as the recipient would. Compare changed rows, ordering, exact writers and evidence with the expected state. Prove the remaining records unchanged through the parent proof and restricted write set. Use [partial validation](../../../crates/urbudget-core/src/domain.rs) with the untouched capacity and amount contribution, and check schema and posting facts at each save. A same-value write may change only ownership.
5. Maintain exact serialized checkpoint size for the matching wire view at a verified generation. Derive changes using the same serializer for old and new entries, key escaping, writer insertions and removals, delimiters and omitted fields. Use checked arithmetic. Reuse the publisher's existing small-delta predicate only when proven. Any uncertainty, near-limit image or changed serialization rules invoke full packing and existing limit checks. Keep the 32-version checkpoint policy, 256 KiB framed delta cap, and the 512-edit prefix limit.

**Fallback has a boundary.** Before freeze, an unsupported valid edit can run through the full engine. A changed token or parent restarts planning from fresh input. Damaged evidence, unknown formats and inconsistent history stop recovery with the file preserved. After freeze, only the exact durable operation may be resolved. A logging or feature switch must never reseal a pending upload.


## 3. Delivery sequence

Each stage ends in a reviewable local change with its own stop condition. Keep the fast path disabled by default until its qualification passes. A can ship independently. B stays in the test harness until the comparison passes.

[Stage 6.8](stage-6.8.md) follows these trials with a disposable service integration. It keeps file conversion disabled.

### 6.7A · Establish the baseline and remove duplicate reads

1. Extend [register_memory](../../../crates/urbudget-core/tests/register_memory.rs) with separate counters for local authoring, suffix compaction, totals, binding reads, personal reads and settlement, resolution, encoding, verification, freeze, retry and acknowledgement. Count full ledger clones, scans, checkpoint serializations, bytes read and written, and fallback reasons. Capture process peaks and file growth separately. Record counts and durations only. Exclude text, paths, identifiers, personal fields, keys and payloads.
2. In the current-head dirty case, use the header and personal stamp to route to the store. Perform the authoritative read once there. Compare again with the selected head, saved token and access under the lock. Missing, stale or inconsistent inputs return to reconciliation. Preserve incarnation quarantine, catalog repair, editor holds and personal push retries. Continue to recheck after any wait.
3. Test reuse of an already valid totals cache through a memo-only receive. Retag after commit only if the actual change cannot affect the numeric summary and the month, reference month, day, schema and previous token all match. Check against a fresh calculation. If no valid summary exists, compute it normally and measure that cost separately. Leave general totals calculation alone.

**Exit.** A normal dirty upload has one authoritative binding load, an interrupted request still uses the existing journal, and old and new service traces agree on all decisions. Repeat the direction-switch test and the Stage 6.6 comparison. If the remaining cost is acceptable for realistic budgets and mobile memory, stop here.

### 6.7B · Prove the limited publisher without changing storage

1. Extract the verified parent and touched-row validation from [register receive](../../../crates/urbudget-core/src/store/register.rs). Add a capability check for the private memo case. Keep writer lookup bounded. On the legacy format, measure the cost of reading the existing writer map explicitly. A lookup that decodes the whole binding does not count as incremental.
2. Run the candidate calculation in a test-only comparison mode. Execute the full publisher and proposed publisher from the same parent, queue, IDs and revision cut. Compare canonical plaintext effects, full reconstructed result, ownership, proofs, outcomes, reversals, notices and checkpoint choice. Compare the saved local projection independently. Send **one** request using the existing publisher. Avoid comparing separately randomized ciphertext.
3. Exercise A, B and A-again writes, a later equal-value writer followed by Undo, stale prior owners, missing targets, over-limit values, same-connection changes and a second connection committing a change and reversal. Count coverage of the limited path so a blanket fallback cannot pass.
4. Keep the persisted Stage 6.6 record unchanged. Where a full candidate is required, materialize it through the reference path and account for the cost. This phase proves behavior and estimates savings. It cannot establish end-to-end incremental performance.

**Decision gate.** Require zero differences and a measured residual bottleneck in reconstruction or writes after A. Compare allocation, CPU and disk savings against the additional cache and recovery work. If the limited path is rarely eligible or savings are small, retain A and the tests. A file upgrade needs evidence from realistic usage and an independently tested downgrade path.

### 6.7C · Add a versioned local confirmed history, reader first

If the gate passes, keep **one** authoritative checkpoint and one bounded history of subsequent confirmed changes per converted file. This replaces the old receive suffix in that file. The visible financial tables continue to represent the user's local budget. Do not add another complete live ledger or a parallel outgoing history.

| Proposed storage | Contents and invariant |
| --- | --- |
| Existing checkpoint table, renamed `sync_confirmed_checkpoint` during conversion | A complete validated checkpoint. The rename invalidates old prepared queries. All consumers use the confirmed-state access layer to find the current tip. |
| `sync_confirmed_head`, singleton | Format, checkpoint generation and checksum, current sequence and checksum, confirmed version, acknowledged local revision, body count and bytes. Bind the generation to the full remote identity. |
| `sync_confirmed_step`, key (generation, sequence) | Parent and resulting version, covered local revision, ordered local transaction changes and exact writer mutations, previous checksum and checksum of the versioned body. A step may have no row change. |
| `sync_catchup` | Only a real unresolved server gap on converted files. Preserve the old compatibility meaning on unconverted files. |
| Derived indexes | Bounded, discardable writer and row lookups, capacity totals and wire sizes keyed by generation, tip and view. Discard on disagreement. They cannot authorize a change independently. |

* Sequence, server version, local revision and library delivery sequence are different counters. One receive may cover several contiguous pages. One publication may cover several local revisions. An adjacent accepted upload advances exactly one server version. Handle no-op edits and withdrawn tails that advance local revision without a new server version through the existing full settlement path initially.
* Start with the [existing history bounds](../../../crates/urbudget-core/src/sync_storage/suffix.rs) of 31 entries and 8 MiB of bodies. Also bound represented server pages since the checkpoint. Validate continuity, ordered writer application, total sizes and terminal tip at cold open and after an untrusted change. Test exact-boundary and one-past cases. Preserve the full replay order when an insertion is later replaced.
* Rebuild verified warm state from the checkpoint and history. Reuse the same append and materialization rules for incoming pages and locally accepted changes. Receives commit financial rows and advance the local revision once per batch. Local confirmations leave those already saved rows and their revision untouched. Keep only needed before-images and bounded writer data in addition to the existing window. Include allocation of derived state in the benchmark. For large writer maps, use an indexed, rebuildable local lookup only if profiling warrants it. Until then, a cache miss that cannot be satisfied safely uses the full path.
* Protect the checkpoint and accepted steps from in-place amendment. Require a new generation for replacement. On a warm connection verify the exact generation, tip and connection proof under the transaction. Across another connection or a restart revalidate the durable chain before using it. A checksum detects accidental inconsistency. It grants no authority to accept server data. Preserve local validation even if rechecking a cold parent still costs a full scan.
* Full replacement validates the materialized state and installs the new checkpoint, head, history removal and any required gap changes atomically. Do this on a real checkpoint, bounded-history overflow, structural change or full reconciliation. Never compact a pinned parent behind a prepared request. Choose full preparation before freeze when the planned append would exceed bounds. If the frozen operation later needs full settlement, use its original evidence in the receipt transaction.
* Support both readers before enabling any new writer. First exercise the storage adapter against synthetic databases with full materialization. Replace raw binding and catch-up SQL in the scheduler, store, ordered history, recovery, lifecycle decisions, diagnostic and maintenance commands. Include clear, adoption, reset, detach, retirement, backup and restore. The compatibility trigger that clears the old suffix must never clear a real gap on a converted file.

**Exit.** Full materialization agrees with the reference binding after every operation, across restart, compaction and rollback. No reader mistakes the checkpoint for the tip and no old process can author against a stale checkpoint.


### 6.7D · Connect freeze, retry, receipt and compaction

See the [local implementation and qualification report](stage-6.7d.md). File conversion stays disabled.

Introduce local journal version 2 only for the converted format. Keep the version 1 reader, parent hashing rules and offline expansion byte-compatible. Reuse the existing prepared slot and execution table. The new marker must fail closed on unknown versions.

1. **Freeze.** Under `BEGIN IMMEDIATE`, recheck the parent proof, revision, exact ordered prefix, identity, access, schema, resource state and absence of a real gap. Bind the checkpoint generation and tip, prefix digest, operation, original request, local patch, writer changes, decisions, lineage and reversals in the versioned record. Persist the pair together. A collision succeeds only on exact equality. Never choose a second operation ID for uncertain delivery.
2. **Reserve.** Preserve [library delivery](../../../crates/urbudget-core/src/budgets.rs) order. The separate read-only connection must still compare the committed durable request and both journal halves in one snapshot. For fresh preparation, carry an internal proof of the verified generation, head and operation from the committing store, then compare those with the immutable database references. This proof is unavailable on restart. Missing or changed evidence requires full verification before reservation. Do not bypass the check to hide a second scan. If this optimization cannot be proven, keep the full read and account for it.
3. **Deliver.** Retain the one account slot, installation and sequence. Reuse the original ciphertext. Probe an uncertain receipt through the existing service. Preserve cancellation, replacement installation, passphrase reset, quarantine and personal publication rules. Keep the existing lock order between the store and library.
4. **Confirm.** Persist the verified receipt in the library first. In one budget transaction verify operation, digest, outcome, version, proof list, IDs, ordinals and frozen input. Record the original outcomes and reversals, pin evidence for later pending Undo, advance the confirmed state as below, retire only covered entries, set dirty from remaining work, mark terminal and remove execution evidence atomically. Retain the terminal receipt until library completion is durable. Update or invalidate caches only after commit.
5. **Read again.** A new edit after acceptance must use the latest confirmed writers. Remove eager compaction for converted files only. Audit `checkpoint_writers`, `visible_writers`, `settle_if_empty`, `without_tail`, `import_pending`, `has_local_work` and `sync_probe`. A single memo must not silently trigger full binding replay on the next local save.

| Outcome | Required transition |
| --- | --- |
| Accepted next version | Append the frozen local result and writer changes, advance the tip and covered revision. Preserve any later financial rows, local queue and drafts. A newer local revision alone does not invalidate the original receipt. |
| Accepted with missing versions | Use the existing full gap transition from the verified parent. Persist the original base, provisional evidence and real catch-up target. Do not install the provisional candidate as confirmed. Block a new publication until reconciliation. |
| Rejected or cancelled | Keep confirmed state and authored work. Finish the operation using existing rejection or cancellation semantics. Any subsequent withdrawal or rebase remains a separate checked transition. |
| Duplicate terminal reply | The exact receipt succeeds without reapplying anything. A conflicting reply fails. |
| Missing parent, malformed body or unknown version | Preserve the slot, file and queue. Return recovery or update-required state. Do not silently start a new chain. |

**Exit.** Crash injection and differential tests must pass for every row of the table. A fresh private memo with a warm parent must avoid a second whole ledger, full candidate replay and full binding rewrite. Report any remaining parent scans, including checks on library connections. A full scan on every warm save fails the CPU objective.

### 6.7E · Extend eligibility by operation and visibility

[Local results and remaining gates](stage-6.7e.md) cover the subset below that passed differential and allocation checks. The writer remains confined to disposable tests.

* Add private payee changes after proving no bank, import or other side effects. Treat status changes separately because clearing, transfer legs and posting facts can interact. Prove each before enabling it. Keep imports, deletes, reorders, splits, transfers, schedule posting, loans, bank matching, multi-step commands, merges and unknown action versions on full execution until separately covered.
* Enable shared memo edits only after validating the account's grant, role, write revision, epoch, trust, rotation state, personal stamp and learned visibility. Compare the recipient view and writer map independently of the complete local result. Reuse [audience rules](../../../crates/urbudget-core/src/audience.rs). A changed private field, unresolved personal record or visibility change requires the existing personal-first/full path. Never derive a local candidate from filtered wire data.
* For a stable shared view, prove which personal cells and writer paths the edit can affect. Reuse only verified unchanged data. Measure `own_record`, `settle`, filtering and join separately. A fresh personal stamp alone cannot prove the absence of an unsent personal change. Include original bank wording, import deduplication and assistant notes in fixtures.
* Keep both complete receive and publication engines available. Enabling a supported case requires differential parity and an observed benefit for that case. Adding support for complex operations is optional.

## 4. Upgrade, interruption and rollback

**Compatibility choice.** A and B preserve today's formats. For C onward, prefer an explicit, reversible per-file upgrade over a silently incompatible history. This would temporarily prevent direct opens of a converted file by a previous app. Other devices retain their own files and continue using the existing wire protocol. If direct downgrade of the same file is a release requirement, stop at B unless an equally safe representation is proven.

* Stage C reserves SQLite storage 6 and writer 15 for disposable files. Recheck availability before enabling conversion. At `f7306b70` the maximum SQLite storage protocol is 5 and the ordered writer is 14. These are separate from the budget schema. Require a reader fence for cold opens and writer triggers for old connections already open. Cover all financial, binding, queue, execution, access, history, personal, lifecycle and new tables. The current [writer guard list](../../../crates/urbudget-core/src/sync_storage.rs) alone is insufficient. Audit raw library paths which may skip normal open checks. Preserve recognition of every historical floor.
* Ship dual readers and a tested converter before enabling writes. Never expose a partially converted state to the Stage 6.6 reader. Keep exactly one active history representation in each file. On a disposable copy first, verify the backup and exact legacy state. Convert only a clean, idle, supported file with current access, no unresolved delivery, prepared or terminal operation, authored edits, catch-up gap, recovery, draft, hold or active lifecycle job. Existing operations finish on their original reader. Defer when unsure. Never upgrade on a read-only probe or ordinary open.
* Coordinate library operations and open stores to exclude new work. Under the budget write lock recheck eligibility, materialize any valid old receive history, compare full binding, financial projection, writers and identity, then atomically install the checkpoint generation, format, empty history and fences. Preserve the prior storage and writer floors. No network calls inside the transaction. After restart the budget's committed format decides the reader. Library bookkeeping must be retryable.
* **Disable** new preparations immediately on a fault. Keep both readers and receipt handlers. Converted files can use full execution and full checkpoint replacement under their new format. Disabling the optimization does not lower a file's floor.
* **Downgrade** only after the current build finishes all receipts and reaches a clean, idle state. Under the same lock materialize and validate a legacy binding, compare writers and rows, remove new history and only the new fences, and retain the highest floor required by current content and prior writers. Reject unsupported content or a pending operation. Reopen on the actual previous executable and sync a new edit before declaring rollback supported. The [Stage 6.6 command](stage-6.6.md#upgrade-and-rollback) handles its own prepared format only. A raw backup restore can replay older account sequences and is unsafe as a routine downgrade.


## 5. Qualification and stop conditions

Treat these as proposed engineering gates. Record the baseline build, hardware, command, data distribution, flags, seed, eligible fraction and reasons for every fallback. Reuse the [Stage 6.6 fixtures](stage-6.6.md#reproduction).

| Test | Required evidence |
| --- | --- |
| Reference comparison | With a fixed seed run identical actions and delivery orders against copied starting states in isolated stores. Force the existing engine on one. Compare after every save, receive, freeze, receipt, restart, Undo and compaction. Include confirmed state, local rows and order, totals, writers and lifetimes, queue cut, reversal lineage, notices, private view, recovery, epoch and cursor. Ignore only intentionally nondeterministic fields. Save the shortest reproducing sequence. |
| Queue and concurrency | Cover 0, 1, 511, 512 and 513 edits, the same row twice, concurrent devices, out-of-order and duplicate receipts, rejection, withdrawal, changed heads, equal writes, tombstones and gaps. Force same-connection and second-connection ABA changes, where a value changes and then returns to its old value. |
| Crash and corruption | Use both transaction aborts and process termination before and after prepare, slot reservation, blob publication, server acceptance, library receipt, budget commit, sequence completion, cleanup, compaction and each migration direction. Include disk full, busy database, broken chains, altered bodies and unsupported versions. Reopen twice. Assert exactly one acceptance or durable recoverable work, with no false clean state. |
| Compatibility | Test real 6.6, 6.5 and 6.4 executables on the same disposable files, including a live old connection. Test tagged and December clients against separate local installations on the same account. Include preexisting full and journal uploads, partial conversions, restore, catalog loss, lost passphrase, account reset and account deletion. Unrelated private budgets must keep syncing under supported combinations. |
| Sharing and revocation | Reuse [household tests](../../../web/scripts/sync-v2-sharing.mjs). Race a pending operation with demotion, removal while locked, grant replacement, ownership transfer, key rotation and personal updates. Verify the existing access gate and protected recovery copy behavior. No new sharing or credential authority is introduced. |
| Resource limits | Exercise the 31/32-page boundary, 8 MiB history, 256 KiB framed delta, existing plaintext limit and just below, at and over 50 MiB encrypted. Include incompressible content and Unicode. Verify unknown actions route to the existing upgrade or rejection behavior. |

### Platform coverage

* **Core and desktop.** Run Rust workspace and host tests, desktop UI, rendered timing, Linux native tests and Windows builds. Exercise running old connections, two windows, file copying, recovery and rollback on native Windows before qualifying that platform. [Desktop sync calls](../../../desktop/src/cloud.ts) should retain the same API.
* **iPhone and iPad.** Exercise [SyncCoordinator](../../../ios/UrBudget/Core/SyncCoordinator.swift) from the foreground and background. Suspend or terminate during preparation and after receipt, then resume, reopen and exchange changes with a desktop peer. Include locked credentials and interrupted file upgrades.
* **Android.** Exercise [NativeServices](../../../android/app/src/main/java/app/urbudget/nativeapp/NativeServices.kt), foreground/background overlap, process death, a worker retry after logout and a later unlock. Verify the same queue and visible rows against a desktop peer. Include the emulator and a memory-constrained physical device.
* **Worker.** Keep the deployed contract unchanged. Run the local Worker, protocol and size boundaries, delivery model, ordering, action, structural, execution, decision and atomic suites. Cover live off, shadow, live, delayed saves and rollback. Platform code should only coordinate lifecycle and expose existing errors. All state transitions stay in Rust.

### Performance decision

1. Compare Stage 6.6, A alone, the full engine on the new format, and the enabled path. Use previous production-compatible builds for comparable private cases only. Alternate run order with fresh processes. Use at least three pairs per important workload. Use 500, 5,000 and 50,000 transactions, sparse and dense writer histories, private and shared fixtures, and both publishing roles.
2. Include cold open, repeated memo saves, the first edit after a receive, alternating writers, a long offline queue, same-row edits during delivery, restart, 96-save mixed sessions and real checkpoints. Report cumulative Rust allocations separately from SQLite memory, resident peaks, lock duration, CPU, bytes read and written, WAL growth and time from save to commit and from commit to display.
3. For the eligible warm memo, propose at most 64 KiB of extra cumulative Rust allocations from 500 to 50,000 transactions at fixed edit and reference size, matching the existing allocation-test tolerance. Check each phase and the full cycle. Require zero full binding decodes, candidate clones, complete serializations or checkpoint rewrites in that warm cycle. Count unchanged rows visited, wire bytes and actual database work. A cache that merely moves the cost into startup or the next edit fails review.
4. Retain the rendered p95 targets of 1 second from commit and 2 seconds from save. Investigate any repeatable increase in owner or editor memory, latency, lock time or checkpoint cost versus the matched baseline. Require a measurable improvement on representative devices, including a physical phone, before accepting the new format. Keep [existing release blockers](stage-6.md#release-blockers) in force.

**Stop immediately** on any reference mismatch, disclosure, stale authorization, unsent edit lost, repeated acceptance, hidden gap, irreversible upgrade or old-writer bypass. Disable new preparation, preserve the files and operation, and reproduce against the full engine. The smallest successful outcome is a measured improvement from A without a format migration.
