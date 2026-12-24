# Stage 6.3 · Owner memory and interrupted uploads

**Local qualification, 22–23 December 2026.** Public sharing stays closed. All measurements use disposable synthetic budgets, local builds and a loopback Worker. No deployment, service configuration, hosted data or installation on physical devices is involved.

## Receiving a large ledger

* The first download moves the verified image into its binding. Pending edits replay against a reference to the accepted ledger. The action interpreter still owns its working copy for retry and recovery.
* Across a download the client compares the whole stored parent, including its writer history and budget. It serializes directly against SQLite's borrowed bytes. Older encodings, whitespace and a different field order fall back to typed equality. A changed parent or unreadable row stops the receive. The transaction uses the existing indexed identity, acknowledged revision and remote version for its separate adoption and monotonicity checks.
* The write borrows the ledger and writers while stamping the revision assigned by the transaction. SQLite owns the serialized parameter before it builds the record and updates its expression index. This preserves the existing binding, display history, owner-only fields and edit proofs.

## Keeping interrupted work readable on previous versions

A private near-limit checkpoint still needs two independent records. The budget holds its exact frozen intent and the account holds the installation sequence and delivery slot. Both contain ciphertext as decimal byte arrays. No database migration, new table, file, key format, server capability, wire change or change to the 50 MiB limit is required.

For payloads of at least 1 MiB, the [storage helper](../../../crates/urbudget-core/src/sync_storage/frozen.rs) counts the ordinary typed JSON bytes without retaining them. It reserves valid, space-padded JSON of the exact length as SQLite TEXT. It releases the padding before SQLite assembles the row, then writes the same typed serializer's output through a 64 KiB buffer using SQLite incremental I/O. Small requests retain the regular insert or update.

The two target columns are unindexed TEXT in rowid tables. The indexed binding uses ordinary SQL. SQLite checks the reservation, so the final bytes depend on the typed serializer, exact size checks, a successful flush and close, and rollback on every failure. The caller owns an immediate transaction throughout. A reader cannot observe an intermediate row. Tests compare stored text byte for byte with the old serializer, including Unicode, escaped characters and all byte values. Temporarily indexing each target column forces SQLite to reject incremental writes after reservation. The tests require no new intent and the original prepared slot to survive. The duplicate operation check also rejects a changed last byte.

For a frozen intent of at least 1 MiB of TEXT, final acknowledgement selects the row ID, state and receipt without materializing the data column. The app reads the typed intent in 64 KiB chunks under the same transaction before installing the accepted ledger. A receipt recorded in the catalog, a terminal budget operation and a retired slot still have separate crash boundaries. There is no change to the ordering of financial writes and sequence advancement.

## Local measurements

The [Stage 6.2](stage-6.2.md) service measurements are the baseline. All peak numbers below are MiB of sampled process RSS on macOS. The Rust development build uses optimization level 3 for the first-party crates. The approximate sleep intervals for process polling were 50 ms for five saves, 100 ms for twenty saves and 80 ms for uploads. These are observed high points, with polling overhead and allocator retention. They are not upper bounds. The Worker, proxy, browser and peer processes are separate.

The 50,000-row test includes setup, initial sync, sharing, edits and the final full read. The owner receives the edits. The editor publishes them. The account roles are distinguished by each process's fixture directory. CPU contention and memory pressure can affect the results.

| 50,000 rows | Stage 6.2 owner | Current owner | Stage 6.2 editor | Current editor |
| --- | ---: | ---: | ---: | ---: |
| Five saves, median of three | 1,134 | 820 | 741 | 735 |
| Twenty saves, other sync and test workloads running | 1,022 | 1,082 | 905 | 959 |
| Twenty saves, current first | 1,152 | 1,008 | 972 | 968 |
| Twenty saves, previous first | 1,243 | 1,254 | 948 | 974 |
| Twenty saves, median of those three pairs | 1,152 | 1,082 | 948 | 968 |

The five-save baseline comes from the prior stage. Current owner peaks were 670, 906 and 820 MiB. The longer pairs ran both binaries again on the same machine. The first pair overlapped other test suites. The next two pairs ran without competing sync or browser tests, while the desktop host compiled. The owner median improved about 28% on the short scenario and 6% on the longer one. Two longer pairs had higher owner peaks and the longer editor median rose about 2%. The earlier Stage 6.1 owner measurements were 987 MiB for five saves and 1,192 MiB in a single longer run. Process high points vary considerably. None of these results establishes a fixed memory ceiling or a gain on every run.

### Interrupted private checkpoint

The previous and current same-engine restart measurements use a previous reader and a fresh random budget on each run. The new record writer trades an extra serialization pass and additional local writes for lower peak memory. The time difference includes machine contention.

| Engine | Encrypted bytes | Peak before / after restart, MiB | First pass / restart and catch-up, s |
| --- | ---: | ---: | ---: |
| Stage 6.2 | 52,210,538 | 2,129 / 1,991 | 7.79 / 6.32 |
| Current | 52,210,338 | 1,638 / 1,567 | 9.17 / 7.75 |

The writer's sampled peaks fell about 23% before restart and 21% afterwards. Both are still substantial. The reader, Worker and proxy are excluded. The fixture exercises the full app service path through the two local databases and an interrupted upload. The separate [object boundary checks](../../../web/scripts/sync-v2-protocol.mjs) passed again. The Worker stored and replayed 52,428,799 and 52,428,800 bytes, rejected an oversized descriptor, truncation and a bad checksum, and recovered from a missing ready marker.

Switching the executable between the successful blob request and the commit tests on-disk compatibility directly. The second peer then uses the version opposite the original writer. Both tests verified exactly one upload and one successful commit, a clean queue and all transaction IDs and memos.

| Write → resume | Encrypted bytes | Peak at write / resume, MiB |
| --- | ---: | ---: |
| Stage 6.2 → current | 52,210,595 | 2,128 / 1,566 |
| Current → Stage 6.2 | 52,210,520 | 1,638 / 1,991 |

## Review across platforms

Desktop, iOS, iPadOS and Android use the same bundled SQLite and Rust core for these writes. Neither the host command envelope nor the transaction patch version changed. The receive path still checks access, the local revision token, prepared operations, incarnation, remote version and the downloaded parent. A fresh installation reads the same checkpoints. A previous build can open the current catalog and finish the original delivery. The mixed-version tests use the local Stage 6.2 engine from `34b63285` for the previous installation.

* The sharing matrix passed 20 scenarios in each of four configurations with live sync off, shadowed, enabled and enabled with slow saves. A rollback rehearsal also passed. Eight targeted upgrades and 26 private sync, repair and preflight checks passed. The matrix includes the tagged client and the December pre-sharing client. It covers continued private sync, offline edits, receipt loss, account isolation, role changes, owner recovery and upgrade-required holds.
* macOS passed 2,234 Rust workspace tests with ten ignored by default. Tests ran in groups to fit on the local disk. The macOS desktop host passed 12 tests with three ignored by default. The production desktop frontend built. Its UI suite passed 1,824 tests with one skipped. The Worker passed 547 tests, nine separate state and delivery tests passed, and the migration and sharing model checks passed.
* A network-disabled ARM64 Linux container passed 1,759 library tests with four ignored by default. The core passed compilation checks for x86-64 Linux and Windows MSVC. Native Windows execution, credential stores and installers are still unverified.
* Android passed all 915 JVM tests and the ARM64 emulator exchange with the desktop service. The Android adapter also passed the x86-64 compilation check.
* The iPhone and iPad simulators each completed 724 tests with three skipped and no failures. Each also passed an isolated exchange with the desktop service. The Rust adapter also passed the physical ARM64 iOS compilation check.

## Foreground latency

The production frontend ran in headless Chromium with 50,000 rows and a single observed window. Each case checked 20 saves. All 60 saves used a single read and patch. The existing-payee case also verified the bank match and original payee. All cases met the 1,000 ms commit and 2,000 ms end-to-end p95 targets. These figures describe that observer only.

| Change | Accounts | Commit to visible p95, ms | Save start to visible p95, ms |
| --- | ---: | ---: | ---: |
| Edit an existing payee | 2 | 355 | 1,217 |
| Append | 2 | 374 | 1,265 |
| Append | 8 | 713 | 1,672 |

## Reproduction

Use the [Stage 6.2 instructions](stage-6.2.md#reproduction) with two separate local service executables. The [near-limit test](../../../web/scripts/sync-v2-sharing.mjs) can switch engines on the original directory after the proxy drops a successful blob response. The separate peer validates all 16,850 ordered IDs and the digest of their random memos. The test asserts one upload, one successful commit and no pending work. The loopback fixture needs several GiB of free disk.

```sh
unset URBUDGET_QA_URL SYNC_QA_RESUME
node web/scripts/sync-v2-protocol.mjs --near-limit
export SYNC_QA_ONLY="near-limit checkpoint"
export SYNC_QA_LOCAL_BINARY="$CURRENT_BINARY" SYNC_QA_PREVIOUS="$PREVIOUS_BINARY"
node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture
SYNC_QA_RESUME="$PREVIOUS_BINARY" node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture
SYNC_QA_LOCAL_BINARY="$PREVIOUS_BINARY" SYNC_QA_PREVIOUS="$CURRENT_BINARY" SYNC_QA_RESUME="$CURRENT_BINARY" \
  node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture
unset SYNC_QA_ONLY SYNC_QA_PREVIOUS
SYNC_QA_ONLY="timed saves" node web/scripts/sync-v2-instances.mjs --sharing --live --measure-shared \
  --samples 20 --sharing-size 50000 --accounts 2 --discard-fixture
```

Retain the [Stage 6 release gates](stage-6.md#release-blockers). Near-limit publishing still allocates large SQLite records and writes substantial local data. Measure memory, available disk, termination recovery, backgrounding, battery use and WebView behavior on physical devices. Signed upgrades, real vaults, Windows runtime, hosted cost and performance, and independent review remain open.
