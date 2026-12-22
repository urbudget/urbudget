# UrBudget sync architecture audit

21 December 2026 · Working tree based on `fd2641fd` including local changes · [Agreed design](../2026-12-21-simple-sync.md) · [Earlier verification](../2026-12-21-simple-sync-results.md) · [Run evidence](observations.txt)

> This is the original audit. See the [implementation and retest report](implementation.md) for the revised design, current results and rollout gates. The failures below describe the earlier build.

**Hold conversion to the action stream.** Two valid saves can create a history that a third device cannot apply. Other saves finish successfully on all three devices and produce the wrong allocations. Both failures survived switching off live notifications. No production settings or application code were changed for this review.

The simple part is delivery. WebSockets wake a reader, the database orders requests, and SQLite keeps unsent work. The difficult part is determining what a Save actually does. The command, the generated difference between budgets, the rules for applying a page, and the list of fields protected by Undo can each give a different answer.

## Findings by impact

| Priority | Reproduced behavior | Scope |
| --- | --- | --- |
| Blocker | A category deletion racing an assignment, or simultaneous removal of opposite split lines, can prevent every tested device from reading the next version. | Protocol 2 action stream. A single device can get stuck on the older paths too. |
| Blocker | Two legitimate funding moves can add to total assigned or erase one destination. All devices agree. | All three write paths tested |
| High | The same two bank edits produce different clearing and duplicate detection depending on how they are grouped. | All paths in the service tests. Also proved with identical input in Rust. |
| High | Undo of an older amount change can reverse a subsequent reconciliation from another device. | All three paths |
| High, less common | Restoring a complete earlier device image leaves a delivered edit queued and masks a newer memo locally. | Both protocol 2 modes |
| Medium | Undo of an unsent new category and its first purchase fails locally. The original save is intact. | All three paths, single client sufficient |

These are six findings, including multiple manifestations of the same design problems. The tests deliberately force collisions. They establish what is possible, without estimating incidence or implying that production customers have encountered it.

### 1. A valid edit can make the stream unreadable

[Reproduction](../../../web/scripts/sync-v2-atomic.mjs#L146) · [Worker admission](../../../web/src/sync-v2/repository.ts#L135) · [Client receipt handling](../../../crates/urbudget-core/src/sync_storage.rs#L1128) · [Reader](../../../crates/urbudget-services/src/cloud/v2.rs#L226)

A and B have applied version 2. In one test A deletes unused Dining and B assigns 123 to Dining. In the other, each device removes a different line from the same two-line transaction, leaving one valid line on each device.

- If A finishes first and B then connects, B cannot apply its pending work over version 3. Its cursor stays at 2 with one queued action. Restarting B repeats the error. The observer can read version 3.
- If B prepares first, A commits version 3 and then B commits, the converted stream accepts B at 4. B correctly records a missing range through 4 and retires the delivered queue entry. A, B and an observer with no local edits all fail on catch-up. Restarting the observer gives the same error. With conversion disabled, the conditional snapshot write prevents this wider failure. B still gets stuck.

The [engine applies a batch and validates at the end](../../../crates/urbudget-core/src/ordered_edits/actions.rs#L567). It has rules for some missing references, such as [purchase categories](../../../crates/urbudget-core/src/ordered_edits/actions.rs#L248). These combinations still reach validation with a [missing category or empty purchase](../../../crates/urbudget-core/src/domain.rs#L327). The validator correctly refuses them. There is no defined result for an otherwise well-formed edit that is no longer applicable. Retrying cannot change those inputs. This is a sync outage for that budget. The evidence does not establish permanent loss of the underlying files.

**Required rule.** Every supported, well-formed action gets a deterministic outcome against current state. A write targeting a deleted category becomes inapplicable. An operation that would remove the last required split leaves the last valid structure intact. Retain its ID and original input for recovery, explain the outcome in diagnostics and keep processing unrelated work. Unknown formats, corrupted content and unexpected validation errors still stop safely. Never catch and discard arbitrary errors.

### 2. Funding moves are recorded as replacement totals

[Reproduction](../../../web/scripts/sync-v2-atomic.mjs#L270) · [Workflow](../../../crates/urbudget-core/src/workflows.rs#L711) · [Assignment recording](../../../crates/urbudget-core/src/ordered_edits/actions/writer.rs#L131) · [Replay rule](../../../crates/urbudget-core/src/ordered_edits/actions/rules.rs#L113)

Food starts with 1,000 assigned. A moves 100 to Coffee. B independently moves money to Dining from the same starting point. Values below are in minor currency units.

| B moves | Expected Food / Coffee / Dining | Observed on all three devices | Recorded movements |
| --- | --- | --- | --- |
| 100 | 800 / 100 / 100 | **900 / 100 / 100** | 2 |
| 200 | 700 / 100 / 200 | **800 / 0 / 200** | 1 |

The first case assigns 1,100 across the three categories. The discrepancy affects assigned amounts. Both moves wrote an absolute Food total of 900. The equal-value shortcut retains both credits. With unequal totals, the displacement rule subtracts the legs of the earlier move and removes its history. The workflow already knew the exact signed changes. The journal represents the final amounts and a separate history entry, then replay tries to reconcile the two.

**Required rule.** A direct assignment sets a value. Later server order wins for two sets of the same value. A move is one operation with two linked signed changes and one ID. Apply it once and derive its history from that operation. These two devices had enough funds for both moves. The engine has no reason to infer a reversal or combine them into one.

### 3. Packaging changes the meaning of a bank match

[Service cases](../../../web/scripts/sync-v2-atomic.mjs#L228) · [Identical-input proof](replay.rs) · [Ownership code](../../../crates/urbudget-core/src/ordered_edits/actions.rs#L508) · [Page finalization](../../../crates/urbudget-core/src/ordered_edits/actions.rs#L657)

A matches a bank row to purchase X. B matches the same row to Y and subsequently corrects Y's amount, making it ineligible. Sending B's two saves together leaves X cleared and recognizes the row on reimport. Sending them apart leaves both purchases uncleared and the row is no longer recognized as a duplicate.

The separate Rust test extracts A's confirmed budget and writer map and B's two stored actions from SQLite. It runs the **same ordered actions** in one call and in two calls with state carried forward. The final budgets differ while the writer maps are equal. No WebSocket, timing, UI or different author inputs enter that comparison.

Ownership is resolved after the entire page. An intermediate winner can permanently revoke a previous valid claim when a page ends there. A later correction can remove the winner without revealing its predecessor. The plan requires the most recent eligible claim to remain effective.

**Required rule.** Keep explicit claims and withdrawals in the engine. Derive the owner, inferred clearing and duplicate index from the same surviving facts. Preserve manual status decisions separately. A checkpoint must retain all facts needed to answer the next edit. Network page boundaries have no financial meaning.

### 4. Undo can affect a field outside its guard

[Reproduction](../../../web/scripts/sync-v2-atomic.mjs#L323) · [Guard creation](../../../crates/urbudget-core/src/ordered_edits.rs#L290) · [Declared writes](../../../crates/urbudget-core/src/ordered_edits/actions/owners.rs#L49) · [Implicit status change](../../../crates/urbudget-core/src/ordered_edits/actions.rs#L432)

A changes a cleared purchase from −1,000 to −2,000 and both devices sync. B reconciles it and successfully uploads. Before A learns of B's reconciliation, A presses Undo. All three devices converge to **−1,000 and cleared**. The newer reconciliation no longer protects the amount it confirmed.

An [amount edit sets a release flag](../../../crates/urbudget-core/src/ordered_edits/actions.rs#L195). Applying it can downgrade a reconciled status even though the inverse did not explicitly target status. The writer map is updated from declared paths [before applying the action](../../../crates/urbudget-core/src/ordered_edits/actions/owners.rs#L121). It can miss these effects and record attempted writes that were later suppressed.

**Required rule.** Tie a reconciliation to the amount, account leg and date it confirmed. An inverse that would invalidate a subsequent reconciliation is superseded as a unit. A new deliberate edit remains subject to the normal editor rules. Generate guards and writer metadata from the same engine operation that determines effects. Unrelated later memo edits must still survive.

### 5. A receipt prevents a duplicate but cannot always clear the queue

[Reproduction](../../../web/scripts/sync-v2-atomic.mjs#L92) · [Server rejection](../../../web/src/sync-v2/repository.ts#L143) · [Receipt lookup](../../../web/src/sync-v2/index.ts#L260) · [Delivery result](../../../crates/urbudget-services/src/cloud/v2.rs#L2482)

I copied a stopped synthetic device's entire directory after a local save and before upload. The device then sent that save, B published a newer memo, and I started A from the earlier image. On three consecutive passes A received `edit_reused`. It had applied through version 4 and still held one queued edit. It displayed “initial” while the observer displayed “later”. This simulates a full device rollback, distinct from the app's ordinary budget import.

The normal retry of a frozen installation request is protected. The earlier image has the same action ID in a **new** upload. The Worker rejects the request, protecting the remote memo. The client does not reconcile the journal with the permanent per-action receipts in this path. Today's lookup returns a digest for the original request, which may contain several actions.

**Required rule.** Deduplicate by immutable action identity within the budget incarnation. Match fetched edits to pending IDs before projecting the remaining queue. After compaction, use a durable per-action content commitment or authenticated original evidence so a different batch can prove the same action. Honor the original position for identical content. An ID with different content is an integrity failure. Never clear the whole request just because one ID was previously accepted.

### 6. Even unsent Undo can depend on application order

[Reproduction](../../../web/scripts/sync-v2-atomic.mjs#L310) · [Category delete filter](../../../crates/urbudget-core/src/ordered_edits/actions.rs#L645) · [Local equivalence check](../../../crates/urbudget-core/src/ordered_edits.rs#L360) · [Queue withdrawal](../../../crates/urbudget-core/src/ordered_edits.rs#L269)

A single supported multi-step save creates a category and its only purchase. Immediate Undo returns `ACTION_MISMATCH` before reaching the code that would withdraw the unsent action. The category deletion checks the still-present purchase before the patch removes it. The check correctly aborts and preserves the original save. This test uses the native edit API. It does not assume every platform exposes that exact two-step form.

**Required rule.** For a definitely unsent tail, remove the identified action transactionally and rebuild the affected projection. For a delivered action, evaluate the whole inverse against the proposed final structure. The outcome must be independent of the ordering of collection updates.

## Is it easy to reason about?

For a normal memo and a clear, yes. The [control case](../../../web/scripts/sync-v2-atomic.mjs#L73) raced both changes and two independently created purchases with identical details. Both purchases, the memo and the clear survived. A new feature involving several records is much harder to reason about. The developer has to follow four descriptions of a single save.

1. The [command and local financial preparation](../../../crates/urbudget-core/src/store.rs#L308) evaluate the budget and compute a patch.
2. The [writer](../../../crates/urbudget-core/src/ordered_edits/actions/writer.rs#L85) scans before and after states to reconstruct an action. There is a dedicated status path. Ordinary saves still infer much of the instruction. The [fallback](../../../crates/urbudget-core/src/ordered_edits.rs#L700) can even synthesize an action from a differing base and saved file with no pending journal or catch-up marker.
3. [Replay](../../../crates/urbudget-core/src/ordered_edits/actions.rs#L567) runs additional logic for funding, payments, bank evidence, categories and refunds. [Pending work](../../../crates/urbudget-core/src/ordered_edits.rs#L679) and [incoming pages](../../../crates/urbudget-services/src/cloud/v2.rs#L269) can group the same actions differently.
4. [Undo ownership](../../../crates/urbudget-core/src/ordered_edits/actions/owners.rs#L121) separately predicts affected properties. [Acknowledgement](../../../crates/urbudget-core/src/ordered_edits.rs#L510) can advance writer IDs from that prediction.

The [local check](../../../crates/urbudget-core/src/ordered_edits.rs#L360) proves the generated edit reproduces one local result on its original input. It cannot distinguish “set Food to 900” from “move 100 out of Food” when Food starts at 1,000. The difference becomes visible on another base. My earlier assessment overstated explicit authoring and the coverage of the Undo guarantee.

### What to keep

- **Shared native storage and delivery.** SQLite [commits edits and the local update together](../../../crates/urbudget-core/src/store.rs#L785). The [frozen upload](../../../crates/urbudget-services/src/cloud/v2.rs#L2445), installation sequence and receipt checks protect ordinary retries.
- **Database ordering and scoped identity.** [D1 records a position for each action](../../../web/migrations/0023_sync_edit_receipts.sql#L3) as budget version plus ordinal within an incarnation. The [client verifies those IDs](../../../crates/urbudget-core/src/ordered_edits.rs#L540). This is one receipt per committed Save in the stream, including multi-field saves. It makes sense to keep linked changes indivisible. A receipt establishes delivery only.
- **Advisory notifications.** The [Worker](../../../web/src/sync-v2/live.ts#L45) signals change and the [native coordinator](../../../crates/urbudget-services/src/cloud/live.rs#L149) wakes the same HTTP reader. No money needs to be visible to the Worker. Increasing wake frequency can shorten the collision window, but these examples include an entirely local failure and a deterministic failure offline.

## Recommended architecture

Keep the database, encrypted payloads and notification channel. Replace the way the budgeting engine describes and applies a change. The design test is whether an engineer can explain a value from the ordered actions alone.

```text
input → author once → immutable action with ID and atomic operations
                            ↓
local SQLite ← apply one action → affected records, actual writes, inverse, outcome
                            ↓
outbox → conditional database append → receipt and wake-up
                            ↓
fetch after cursor → apply one action at a time → refresh affected views
```

1. **Author at the command.** The engine receives touched controls, stable record and line IDs and explicit operations. Resolve generated IDs, dates, amounts and selected records once. Author a field set, a deletion, a linked signed movement or a claim directly. Derive the UI patch and inverse from the result. Remove whole-budget differencing from ordinary authoring. Confine old-file conversion to an explicitly marked import. Keep initial creation and intentional restoration distinct from editing.
2. **Apply one action everywhere.** The same engine function handles local, pending, incoming, recovered and Undo actions. Stage affected records, evaluate structural requirements on their proposed final state, then commit the atomic group or return a defined superseded outcome. Preserve independent operations and both independently entered purchases. Use server order for conflicting ordinary sets. Keep the original intent and reason for any skipped operation recoverable without asking the user to adjudicate it. Derive writer IDs and conditional inverses from actual effects, including dependent facts. Avoid cloning or scanning the full budget for every action.
3. **Use one append rule.** I recommend requiring the expected parent version on every append, as the snapshot path already does. If another device wins, fetch the missing actions, apply the same pending IDs on the new base, then retry automatically. The server only compares versions and IDs. This removes the normal accepted-past-a-gap branch and prevents publishing an untested combination. It costs an extra round trip under contention. This change alone would still strand the second device in finding 1. It needs the engine outcomes above. Preserve the old gap reader until existing deliveries are settled.
4. **Make retries invariant to packaging.** Keep one stable identity and content proof per action. The database checks duplicates before committing a fresh attempt. The client settles an unknown original delivery before rebatching and removes confirmed IDs before replaying the remaining queue. The displayed state is always the confirmed prefix followed by the outstanding actions once. Checkpoints carry the complete engine state needed for future claims and Undo. Page size and checkpoint timing cannot affect meaning.
5. **Give developers a short explanation.** Keep an encrypted or device-local trace of action ID, source, version and ordinal, local revision, affected paths, prior and resulting writer IDs, outcome and technical reason. Reserve plaintext server logs for opaque metadata. A skipped Undo should identify the later writer that blocked it. Avoid logging transaction contents. No sync review screen or financial choices in the delivery service.

For future sharing, scope the stream to the stable budget and incarnation, enforce current membership on append, read and subscription, and record the acting member separately from the device. Retain one order for that budget. Today's [notification routing](../../../web/src/sync-v2/live.ts#L3) and [receipt keys](../../../web/migrations/0023_sync_edit_receipts.sql#L3) are account scoped. No multi-user access was enabled or tested.

### Implementation sequence and release criteria

1. **Contain and characterize.** Hold new conversions. Add these cases to the [existing integration suite](../../../.github/workflows/sync-v2.yml#L57). Require the exact parent at append and exercise automatic catch-up. Keep old and new readers compatible or fence the new format with a minimum supported writer. Preserve failing logs for offline repair tests.
2. **Replace the write path once.** Define the action and outcome contract in the core, then convert each writer family to it. Start with funding, structural edits, claims and Undo. Include schedules, imports, bulk edits, automated writers, backup restore and supported legacy files. Exercise command and replay side by side in tests. Remove the inferred normal writer, the page-level financial rules and the parallel ownership predictor once coverage is complete. Do not maintain two production decision paths.
3. **Prove the contracts before conversion.** For each fixture and generated edit history, assert all of the following.
   - Replay as one list, one action at a time, every possible cut of short lists, and across 511/512/513 and checkpoint boundaries. Compare budget, evidence, ownership, dispositions and remaining outbox.
   - Start two devices on one base. Exercise both server orders, a lost response, a stopped process and full image rollback. Include a following unrelated purchase. Require all three devices to read it and drain eligible work. A deliberate repeated purchase survives. A repeated delivery has one effect.
   - Compare with independent expected values. Total assigned is conserved by a move, Undo cannot invalidate a later reconciliation and corrections cannot discard an eligible match. Agreement between clients alone is insufficient.
   - Run diagnostics against an invalid old stream before considering recovery. Rebuild from the last trusted checkpoint and retained edits on an isolated copy. Never acknowledge unknown or corrupted data as a superseded action.
4. **Roll out independently.** Test production-compatible migration and socket lifecycle in hosted staging, physical phones and desktop operating systems. Measure retry rate, oldest pending age, time blocked at a version, and catch-up latency during contention. Enable conversion separately from live wakes. Disabling new enrollment does not revert an already converted budget.

## Platform and test evidence

| Surface | Path reviewed | Fresh checks |
| --- | --- | --- |
| Shared Rust engine and native service | [Save](../../../crates/urbudget-core/src/store.rs#L1449), [history](../../../crates/urbudget-services/src/edit_history.rs#L213), [protocol 1](../../../crates/urbudget-services/src/cloud/sync.rs#L439), [protocol 2](../../../crates/urbudget-services/src/cloud/v2.rs#L2791) | 65 targeted Rust tests and 29 existing three-client action tests passed |
| Worker, D1 and object storage | [Protocol](../../../web/src/sync-v2/index.ts#L72), [publication](../../../web/src/sync-v2/repository.ts#L135), [receipts](../../../web/migrations/0023_sync_edit_receipts.sql) | Web check passed, including 468 tests. Local Worker used for new probes |
| Desktop | [Edit steps](../../../desktop/src/steps.ts#L15), [Tauri](../../../desktop/src-tauri/src/cloud/sync.rs#L20), [wake and reload](../../../desktop/src/cloud.ts#L167) | 64 focused UI tests on macOS |
| iPhone and iPad | [Write](../../../ios/UrBudget/Core/BudgetStore.swift#L902), [foreground and background sync](../../../ios/UrBudget/Core/SyncCoordinator.swift#L230) | 25 sync and funding tests on each simulator |
| Android | [Edit guard](../../../android/app/src/main/java/app/urbudget/nativeapp/BudgetEditGuard.kt#L18), [bridge](../../../android/app/src/main/java/app/urbudget/nativeapp/NativeServices.kt#L127), [background worker](../../../android/app/src/main/java/app/urbudget/nativeapp/SyncWorker.kt#L10) | 34 focused JVM tests passed |

The new three-device cases use real native service processes, separate SQLite stores, local D1 and R2, and controlled HTTP timing. They invoke the same service used by the clients. They explicitly request sync to control the order. A live-enabled configuration here does not measure socket latency or prove background delivery. The shared code reproduced the failures. The tests bypassed individual native screens.

| Local configuration | New probes passed | New probes failed | Effect of the structural race |
| --- | ---: | ---: | --- |
| Protocol 2, action stream, live on | 2 | 10 | All three failed catch-up |
| Protocol 2, action stream, live off | 2 | 10 | All three failed catch-up |
| Protocol 2, compatibility mode, conversion and live off | 2 | 10 | Second device failed, observer remained readable |
| Protocol 1 | 1 | 7 | Offline cases only. No protocol 2 commit barrier or per-edit receipt test |

The two passing protocol 2 cases are the independent purchase control and the batched bank match. The separate [identical-input Rust assertion](replay.rs) also failed. The [checked-in Worker settings](../../../web/wrangler.jsonc#L55) disable live and fast saves. I did not inspect deployed flags or use production accounts. Windows, Linux, physical hardware, the Android emulator, full app background behavior and hosted staging were outside this run.

### Reproduce from the repository root

Use the existing development dependencies for the project's sync QA scripts, including Node with `node:sqlite`, Rust, Wrangler and installed web dependencies. The tests use synthetic accounts and loopback only. Run sequentially. These reproductions now run as regression checks. The old protocol is exercised through migration.

```sh
cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa
audit=docs/plans/2026-12-21-sync-architecture-audit
node "$audit/run.mjs"
sh "$audit/replay.sh"
node "$audit/run.mjs" --live-off
node "$audit/run.mjs" --compat
node web/scripts/sync-v2-checks.mjs --only X02
```

For a single failure, use `node "$audit/run.mjs" --only category-race`. Run the default or live-off `match-batched` case before the Rust proof. The [runner](run.mjs) reuses the existing QA harness in an ignored build folder, without altering the app or the Worker implementation. [Captured excerpts](observations.txt) include the cursors, queues and observed outcomes.
