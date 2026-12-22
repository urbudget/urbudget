# Stage 6.5 · Incremental sync for open budgets

**Local qualification, 23 December 2026.** The common receive path now keeps memory for changed transactions, their reference data and a bounded history of edits. This applies to an open, clean budget with a verified parent. The existing window cache still holds the ledger. The sending device and full checkpoints still need memory proportional to budget size. All fixtures used disposable local accounts and files. The Worker, wire format, storage protocol number, upload limit and rollout settings are unchanged.

## Receiving a transaction change

1. The [service](../../../crates/urbudget-services/src/cloud/v2/read.rs) checks for a range of up to 31 resolved effects pages. It authenticates every page and checks its parent version, outside the store lock. It keeps downloaded bytes available to ordinary replay if it encounters a checkpoint, an incompatible page or a race. Up to 8 MiB of downloaded content can use the incremental path.
2. The [store](../../../crates/urbudget-core/src/store/register.rs) establishes the first parent by comparing the persisted open budget with the full verified binding. It checks shared visibility, reconstruction of personal fields and whole-budget limits. Subsequent receives can reuse that proof while the revision, SQLite data version and connection change count, resource access, identity, personal stamp and cache generation agree. Recovery, drafts, pending uploads, local edits and access holds still take precedence.
3. The [effects interpreter](../../../crates/urbudget-core/src/ordered_edits/effects/register.rs) derives the transaction IDs from the operations. It borrows the open ledger, copies only affected transactions and the account and category tables, and applies the same writer and per-save checks as full replay. The [validator](../../../crates/urbudget-core/src/domain.rs) includes the untouched rows' contribution to transaction, split, expanded entry and numeric limits. Shared changes are applied to the shared view. Personal fields are restored before saving.
4. One immediate SQLite transaction rechecks the parent and access, writes the affected financial rows, advances one local revision and records the resolved changes with ordered writer decisions. An equal-value write still advances ownership. A failure on the last save or during the database commit leaves the old state in place. The window cache changes only after commit.
5. The [local history](../../../crates/urbudget-core/src/sync_storage/suffix.rs) holds up to 31 committed batches and 8 MiB of bodies. A full read combines replacements by ID, keeps insertion order, traverses the old ledger once and replays the writer decisions in order. A checkpoint replaces the history. The next local edit folds it into the regular binding within the same transaction as the edit.

This reduces allocations on repeated receives. Looking up affected IDs still scans the cached transactions. Growing the transaction vector can occasionally reallocate it. The first verification, closed budgets, incompatible or structural changes such as reorder and deletion, visibility changes, merges and periodic checkpoints still use full-budget work. The shared view and a person's private record also have a resident cost. The current measurements do not establish a bound on total process memory.

## Upgrades and rollback

The new SQLite table is additive. Older files open with an empty history. A previous sharing-capable app sees the same checkpoint and a required catch-up version it already understands. A database trigger prevents it from appending an edit against stale writer information. **After downgrading with incremental changes pending, sync once before editing that budget.** The old build replays the authenticated pages and writes its normal checkpoint, which clears the incremental history. The current build can edit offline immediately. A genuine gap after an upload continues to block publication.

The [upgrade rehearsal](../../../web/scripts/sync-v2-sharing.mjs) starts with unsent and concurrent edits, upgrades the same directory, receives two additional pages in one commit, rolls back, publishes on the previous build, upgrades again, edits offline and rolls back with work waiting. Each reopen checks personal data and the exact transaction IDs. Separate tests cover failure between row and history writes, interrupted publication, missing history entries, role and access changes and writer ownership after reopening.

## Sending and next architectural step

Publication now releases the earlier scheduling copy before sealing, reuses the candidate when the visibility filter leaves it unchanged and compares the borrowed parent with SQLite under the upload lock. It retains the typed comparison for legacy representations. The sender still resolves a complete candidate and stores the restartable operation in the format previous readers expect.

For change-sized sends, the next step is a versioned local outbox that pins a verified parent and stores the ordered decisions, affected rows and immutable request together. Receipt application must recreate exactly the originally sealed result even after more local edits. Before enabling that representation, qualify interrupted upload, undo, concurrent edits, personal records and recovery on both sides of an upgrade. An older client must either find a complete legacy candidate or be prevented from publishing until a compatible build resolves the pending operation. Checkpoint creation and large imports need separate streaming work.

## Measurement method

The [allocation regression test](../../../crates/urbudget-core/tests/register_memory.rs) counts cumulative bytes requested from the Rust allocator in a dedicated test executable. It measures the second receive, including the cursor check, construction of the decoded memo change, validation, durable write and cache update. It compares 500 and 50,000 transactions. The shared owner has private import metadata on every tenth transaction, including the first edited row. Each case reopens the file and checks rows and writer evidence. This excludes the first verification, pre-existing cache, native SQLite heap, network, cryptography, UI and OS allocations. Cumulative bytes and peak resident memory measure different things.

The end-to-end fixture uses a real local Worker and the optimized first-party Rust crates. One device adds a transaction and changes three cleared statuses per four saves. The owner receives each change. Sampling uses the RSS of each client process roughly every 100 ms, including setup and final checks. The Worker and browser run in separate processes. Sampling can miss brief peaks. The optional history inspection reads only metadata and body lengths from the disposable database.

## Results

| Warm receive | One memo, 500 rows | One memo, 50,000 rows | 64 memos, 50,000 rows |
| --- | ---: | ---: | ---: |
| Private budget | 22,697 B | 22,697 B | 566,427 B |
| Shared owner | 29,850 B | 29,850 B | 624,638 B |

In both cases the measured allocation stayed constant for a 100-fold increase in transactions. The assertions allow 64 KiB of variation. This is evidence for the measured path only. A newly appended row can grow the existing window vector. Cold verification and the sender's frozen candidate can dominate process peaks.

### Repeated saves on 50,000 transactions

The two builds ran sequentially on the same Mac and local disk, after the other tests and builds finished. Each used fresh processes and 96 saves. Each run verified the saved IDs and statuses. The owner received the changes and the editor published them. Catch-up ends when the receiving service observes the change. The separate foreground test includes rendering.

| Local build | Owner peak RSS | Editor peak RSS | Median catch-up | Catch-up p95 | Save start to catch-up p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 6.4 | 1,019.6 MiB | 995.1 MiB | 327 ms | 402 ms | 1,410 ms |
| 6.5 | 713.7 MiB | 951.2 MiB | 77 ms | 205 ms | 1,250 ms |

The new build used the incremental path 93 times. The other three receives replaced the full checkpoint. The largest accumulated batch history was 11,927 bytes of serialized bodies, excluding SQLite overhead. One paired run measures the difference in this fixture. It cannot establish the distribution of peak memory across devices.

In this run peak RSS fell 30% for the owner and 4.4% for the editor. Two earlier runs during concurrent builds reached 777 and 607 MiB for the owner and 972 and 820 MiB for the editor. These were development builds at different points in the change. Use the sequential pair above for comparison. The slowest individual save took 2,910 ms end to end, including 111 ms after commit. It was a 228-byte change. This run does not explain the delay before commit.

### Foreground latency

The production frontend ran in a local headless Chromium profile on a 50,000-transaction budget. The 20 saves per scenario each produced one native read and one window patch. The payee test also verified the owner's bank match and original imported payee. The targets are 1,000 ms from commit to display and 2,000 ms from save start to display at the 95th percentile.

| Scenario | Accounts | Isolated commit to display p95 | Isolated end to end p95 | Concurrent end to end p95 |
| --- | ---: | ---: | ---: | ---: |
| Edit a payee | 2 | 105 ms | 1,017 ms | 2,299 ms |
| Add a transaction | 2 | 153 ms | 1,090 ms | 2,115 ms |
| Add a transaction | 8 | 216 ms | 1,147 ms | 1,845 ms |

The initial runs overlapped with compilation and other local tests. The two-account cases missed the end-to-end target under that load. All three met both targets when run individually after the builds finished. These observations do not isolate the effect of each concurrent job or establish a latency guarantee on slower devices.

## Review across platforms

* The macOS Rust workspace passed 2,245 tests with ten ignored. Linux ARM64 passed 1,769 library tests with four ignored in a network-disabled container. The Rust core checked for Windows MSVC and Linux x86-64, and the adapters checked for iOS ARM64 and Android x86-64.
* The Tauri host passed 12 tests with three ignored. The production frontend built and the desktop UI passed 1,824 tests with one skipped. The Worker passed 547 tests, nine state and delivery checks and the migration and sharing model checks.
* The sharing matrix passed 20 cases each with live notifications off, shadowed, enabled and enabled with delayed saves. The rollback rehearsal, eight upgrade checks and 26 private, repair and preflight cases passed. This included the previous sharing-capable build, tagged and December clients. The Worker stored and replayed 52,428,799 and 52,428,800 bytes. A lost response after blob publication recovered across both a downgrade (52,210,542 bytes) and an upgrade (52,210,252 bytes).
* Review found that a stale parent was rejected with a generic ancestry error. The comparison now uses the existing verification path for mismatched inputs, preserving the conflict result. The original regression test passed unchanged. The full macOS and Linux runs, 20 live sharing cases and the Android exchange passed on retest. The final lost-response case used 52,210,479 bytes and sampled approximately 1,390 MiB during upload and 1,250 MiB after restart. A cross-connection test initially wrote the current value again. SQLite can elide the write, so the test now commits a change and a reversal before trying to use the old cursor.
* Android passed 915 JVM tests and an ARM64 emulator exchange with a desktop peer. The iPhone and iPad simulators each ran 724 tests with three skipped and no failures. Both completed a sharing exchange with a desktop peer.

Keep the [release gates](stage-6.md#release-blockers). Native Windows execution, physical mobile memory and battery, hosted load, independent review and production rollout remain unqualified. The work here is local.

## Reproduction

Use the loopback fixture with no remote QA URL configured. Set `SYNC_QA_LOCAL_BINARY` to the current local `sync_qa` executable and `SYNC_QA_PREVIOUS` to the preceding sharing-capable version. For the full upgrade matrix, also supply the tagged and December QA executables.

```sh
cargo test --locked --offline --manifest-path crates/Cargo.toml -p urbudget-core \
  --test register_memory -- --nocapture
cargo test --locked --offline --manifest-path crates/Cargo.toml -p urbudget-core \
  --lib sync_storage::tests::register
unset URBUDGET_QA_URL
SYNC_QA_ONLY="timed saves" SYNC_QA_REQUIRE_SUFFIX=1 \
  node web/scripts/sync-v2-instances.mjs --sharing --live --measure-shared \
  --samples 96 --sharing-size 50000 --accounts 2 --discard-fixture
node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture
```
