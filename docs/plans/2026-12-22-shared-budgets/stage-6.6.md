# Stage 6.6 · Versioned incremental upload journal

**Local qualification, 23 December 2026.** A pending transaction edit can survive a restart without storing a second complete budget or loading the budget to recover its request. This applies to private and shared budgets on all clients using the Rust engine. The account sequence, encrypted request, server receipts, budget schema, upload limit and rollout settings are unchanged. All checks use local files and synthetic accounts.

## What gets recorded

The [publisher](../../../crates/urbudget-services/src/cloud/v2.rs) still resolves the exact ordered saves and seals the same payload. Within the budget's immediate SQLite transaction, the [store](../../../crates/urbudget-core/src/sync_storage.rs) checks the revision, token, identity, parent version and edit IDs against the saved queue. The [version 1 journal](../../../crates/urbudget-core/src/sync_storage/journal.rs) uses the existing two tables.

* The unique prepared row in `sync_upload_v2` keeps the operation ID, identity, expected server version, revision cut, manifest, encrypted payload, metadata and digest. The candidate field carries an `urbudget-upload/1/` marker and checksum. A future reader must keep the version 1 encoding and checksum rules while these rows exist.
* The matching `sync_execution` row holds the local patch against the verified parent, changed and removed writer paths, and the original ordered outcomes, undo data and lineage. The patch includes any changes to personal fields. A shared wire page omits private information and cannot reconstruct the local result by itself.
* The journal pins the exact stored parent bytes and the ordered revisions, lengths and bytes of the covered authored edits. A separate checksum binds the version, serialized request and execution body. These checks detect accidental inconsistency between local records. The existing authenticated wire checks still govern network delivery.

Only resolved `effects-1` deltas with a compatible parent use the journal. Initial publication, periodic checkpoints and older full candidates retain the existing representation. Changes that cannot be represented exactly, including changes involving unsorted legacy assignments, use the full candidate. Reordering a collection can require the complete key order. A local write first folds [Stage 6.5](stage-6.5.md) incoming changes into the parent.

## Crash recovery

| Interruption | Recovery |
| --- | --- |
| Before the budget transaction commits | SQLite rolls back both halves. The local edits remain queued. |
| After preparation, before account delivery | The current reader verifies the frozen request and journal in one database snapshot. The library compares the durable request before allocating its delivery slot. |
| During delivery or after the server accepted the edit | Retry the existing operation through the account slot. A later local edit, including another edit to the same row, remains outside the frozen revision cut. |
| While recording an accepted receipt | Restore the candidate from the pinned parent and patch. Verify the original proofs and ordered decisions. Advance ancestry, record undo and outcomes, retire only the covered edits and mark the receipt terminal in one transaction. An abort restores the prepared operation. |
| A receipt skips server versions | Keep the original parent and the confirmed writer evidence. Fetch through the gap before publishing again. |
| Rejection | Record the result, leaving the authored edits and parent in place. |
| After the budget commits, before the library completes | The same terminal receipt is idempotent. A different receipt fails. Cleanup follows durable completion of the account slot. |

Unknown versions, inconsistent records, a changed parent or missing covered edits stop local recovery. Preserve the database, its SQLite sidecars and the library together. Do not delete an operation or synthesize a replacement from the current screen.

## Upgrade and rollback

An upgrade reads existing full pending uploads in place, including their original request bytes and execution. No eager conversion runs when opening a file. After sync finishes, prior sharing-capable builds can open the usual checkpoint. The rollback test also exercises a Stage 6.5 reader with incoming changes still pending compaction and a Stage 6.4 reader that must fetch through its catch-up marker.

**Finish sync with the new build before downgrading.** While a journal is pending, older builds cannot parse the candidate as a budget. A previous build can retrieve an existing receipt but cannot apply a partial ledger. An unresolved account slot can block sync unlock for the entire account on that build. Return to the newer build to finish it.

For an offline rollback with a prepared journal, close the app and use the current build's local maintenance command once per affected budget. The QA executable provides this command. The app UI has no downgrade command.

```sh
cargo run --locked --offline --manifest-path crates/Cargo.toml \
  -p urbudget-services --features keyring --example sync_qa -- \
  prepare-downgrade /absolute/path/to/budget.sqlite3
```

The command opens an existing file, verifies both records, restores the full candidate and writer evidence, and checks the stored result before commit. It leaves the request, account sequence and server state alone. Allow space for a full candidate and the SQLite transaction. If interrupted, run it again. The command only expands a prepared journal. A terminal receipt awaiting account completion still needs the current build. A successful no-op does not certify that the whole account is ready for downgrade.

## Local measurements

### One pending transaction edit

The [sharing fixture](../../../web/scripts/sync-v2-sharing.mjs) interrupted an upload, closed the service, expanded the prepared operation for rollback and checked equality of the original request and redacted execution decisions. The totals include the UTF-8 request record and execution body for the same transaction status change, excluding the existing parent, SQLite overhead, account delivery slot and WAL.

| Transactions | Journal | Expanded representation |
| ---: | ---: | ---: |
| 100 | 3,851 bytes | 27,427 bytes |
| 50,000 | 3,857 bytes | 12,220,536 bytes |

The [allocation test](../../../crates/urbudget-core/tests/register_memory.rs) reopened a store, then counted cumulative Rust allocations for retrieving one prepared request, including journal validation. It used a small fixed synthetic payload. It excludes opening the database, SQLite allocations, network delivery and applying the receipt.

| Budget | 500 transactions | 50,000 transactions |
| --- | ---: | ---: |
| Private | 16,285 bytes | 16,281 bytes |
| Shared | 17,209 bytes | 17,202 bytes |

The journal removes a full duplicate from the pending record. Reading the request still scans and hashes the parent in 16 KiB chunks. The publisher still resolves a complete candidate, and a shared budget may need a separate shared view. Applying a receipt still reconstructs, validates and writes a checkpoint. Whole-budget memory and CPU costs remain in those steps. Full uploads, large edits and rollbacks can still need substantial free memory and disk space.

### Interrupted full uploads

The loopback Worker stored and replayed 52,428,799 and 52,428,800 bytes. A dropped blob response followed by a restart succeeded within this version and in both directions across the Stage 6.5 boundary. These are sampled process peaks during concurrent qualification on one Mac.

| Sender → restart | Payload bytes | Sender peak RSS | Restart peak RSS |
| --- | ---: | ---: | ---: |
| 6.6 → 6.6 | 52,210,485 | 1,260 MiB | 1,250 MiB |
| 6.6 → 6.5 | 52,210,541 | 1,323 MiB | 1,252 MiB |
| 6.5 → 6.6 | 52,210,472 | 1,390 MiB | 1,252 MiB |

### Foreground delivery

The built desktop frontend ran on a local Chromium profile with 50,000 transactions, 20 saves per scenario. All 60 saves used one native read and one incremental window patch. All met the scenario targets at the 95th percentile, 1,000 ms after commit and 2,000 ms end to end.

| Scenario | Accounts | Commit to display p95 | Save start to display p95 |
| --- | ---: | ---: | ---: |
| Edit a payee | 2 | 111 ms | 975 ms |
| Add a transaction | 2 | 153 ms | 1,025 ms |
| Add a transaction | 8 | 219 ms | 1,098 ms |

### Repeated saves

The two local builds ran sequentially with fresh processes and 50,000 transactions per budget. In each 96-save run the editor added 24 transactions and cleared 72 existing ones. The shorter runs used eight additions and 24 clears. The fixture verifies the final state on the owner. These timings end when the owner's service observes the change. The foreground test above includes rendering. RSS was sampled about every 100 ms and includes setup and checkpoints.

| Build | Saves | Owner peak RSS | Editor peak RSS | Commit to catch-up p95 | Save to catch-up p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 6.5 | 96 | 716.9 MiB | 926.5 MiB | 153 ms | 1,087 ms |
| 6.6 | 96 | 784.6 MiB | 888.9 MiB | 234 ms | 1,334 ms |
| 6.6 | 32 | 777.6 MiB | 763.3 MiB | 190 ms | 1,143 ms |
| 6.5 | 32 | 712.0 MiB | 927.1 MiB | 151 ms | 1,047 ms |

The longer Stage 6.6 run used 93 incremental receives and three checkpoints. Both owner processes reached their peaks in the first quarter of samples, which includes initialization. Over the last three quarters of samples, the owner still peaked higher in Stage 6.6 (656.5 vs 579.4 MiB). The corresponding editor peaks were 888.9 vs 883.3 MiB. Two ordinary status changes took 3,246 and 2,521 ms end to end in Stage 6.6, including 215 and 738 ms after commit. Their payloads were 229 and 228 bytes. The measurements do not isolate the source of those delays.

**Open performance regression.** The shorter pair reversed the order and covered one checkpoint per build. The owner peaked about 9% higher in both pairs and delivery p95 was slower. The editor's overall peak fell in both pairs, with a smaller benefit on the longer run. These results support the storage and retry allocation improvement. They leave whole-process performance unresolved. Before widening rollout, profile owner initialization, publication and receipt processing separately, including time spent verifying the parent and writing full checkpoints.

## Review across platforms

* The [journal tests](../../../crates/urbudget-core/src/sync_storage/tests/upload.rs) cover forced SQLite aborts during preparation, receipt and rollback, restart with later edits to the same row, immutable retries, malformed versions, altered requests, parents, evidence and queue rows, receipt gaps, rejection, ordering and storage growth. A changed legacy assignment order can produce an empty keyed patch. Review caught this and the eligibility check now routes that case through full storage.
* A lost server reply was followed by another local edit, a restart on the previous reader and a return to this version. The old reader refused the journal, the original acceptance settled exactly once and only the later edit required another commit. Both devices saw both changes and the owner's personal data survived. The same test expanded an interrupted upload for the old build, then recovered a full upload from that build on the new one.
* The sharing matrix passed 21 cases each with live delivery off, shadowed, enabled and enabled with delayed saves. The rollback rehearsal, eight upgrade checks and 26 private, repair and preflight checks passed. The matrix included Stage 6.4, Stage 6.5, the tagged client and the December client. The earlier rollback assertion assumed every preceding reader had to discard the received suffix. The test now checks preservation on Stage 6.5 and catch-up on Stage 6.4 separately.
* The [read-only diagnostic](../../../web/scripts/sync-v2-state.mjs) now reads redacted pending decisions in both formats. Fifteen structural tests initially reported a gap on converged files. The diagnostic had interpreted the Stage 6.5 compatibility marker as missing work. It now checks the chain from the checkpoint to the latest revision before reporting those pages as applied. Real gaps remain visible and inconsistent chains raise errors. All 25 structural, 21 execution, 28 decision, 16 atomic, 29 action and 14 ordering cases passed.
* macOS passed 2,252 Rust workspace tests with ten ignored. The Tauri host passed 12 with three ignored. The desktop production build succeeded and 1,824 UI tests passed with one skipped. The Worker passed 547 tests, nine delivery and diagnostic checks, and the migration and sharing model checks.
* Linux ARM64 passed 1,776 library tests with four ignored in a network-disabled container. The Rust core checked for Windows MSVC and Linux x86-64. The mobile adapters checked for Android x86-64 and iOS ARM64. Android passed 915 JVM tests. The iPhone and iPad simulators each ran 724 tests with three skipped and no failures. Both simulators and the Android ARM64 emulator completed a sharing exchange with a desktop peer.

Keep the [release gates](stage-6.md#release-blockers). Windows runtime behavior, physical mobile memory and battery use, hosted load and production rollout remain unqualified. Public sharing remains closed.

## Reproduction

Use local builds of the QA executable. Set `SYNC_QA_LOCAL_BINARY` to this build, `SYNC_QA_PREVIOUS` to Stage 6.5 and `SYNC_QA_PRE_SUFFIX` to Stage 6.4. The full sharing matrix also takes `SYNC_QA_TAGGED` and `SYNC_QA_RELEASED`. Use disposable databases for interruption and rollback tests.

```sh
unset URBUDGET_QA_URL
cargo test --locked --offline --manifest-path crates/Cargo.toml -p urbudget-core \
  --lib sync_storage::tests::upload
cargo test --locked --offline --manifest-path crates/Cargo.toml -p urbudget-core \
  --test register_memory -- --nocapture
node --test web/scripts/sync-v2-state.test.mjs
SYNC_QA_ONLY="upload journal" SYNC_QA_JOURNAL_ROWS=50000 \
  node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture
node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture
node web/scripts/sync-v2-checks.mjs --structural --execution
SYNC_QA_ONLY="timed saves" SYNC_QA_REQUIRE_SUFFIX=1 \
  node web/scripts/sync-v2-instances.mjs --sharing --live --measure-shared \
  --samples 96 --sharing-size 50000 --accounts 2 --discard-fixture
```
