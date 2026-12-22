# Stage 6.4 · Memory during repeated saves and upload recovery

**Local qualification, 23 December 2026.** All files and accounts in the measurements were disposable. The clients used a loopback Worker. The rollout settings, hosted services and public sharing gate are unchanged.

## What changed

The [SQLite record reader](../../../crates/urbudget-core/src/sync_storage/frozen.rs) reads large records in 64 KiB chunks. A SELECT keeps the same snapshot open from the row lookup to the last byte, including on a read-only connection. This applies to sync ancestry, the frozen budget operation and the account delivery slot. Exact comparisons check both lengths and every byte. A differently formatted binding still gets a typed comparison. An operation ID still requires the exact frozen bytes.

For the owner, each incoming save can touch the entire verified ledger. The [binding writer](../../../crates/urbudget-core/src/sync_storage.rs) now computes the size before allocating its buffer at 8,192 or more transactions. A single SQLite expression maintains the three header fields together. Index-only probes choose the installed projection even before the first writable open. The extra serialization pass costs CPU, while avoiding repeated buffer growth. The app makes no process-wide changes to allocator behavior.

The [service](../../../crates/urbudget-services/src/cloud/v2.rs) releases the initial delivery record after checking for a lost receipt, before the delivery path reloads the authoritative state. SQLite validates the temporary space-padded JSON reservation after trimming trailing spaces. This keeps the parser from allocating another large buffer for those spaces. The final write still uses the typed serializer, exact length, flush and close checks under the original transaction. No padding reaches the committed row.

## Upgrade and rollback

* The storage protocol, wire format, object limit, field names, operation identity, writer floor and receipt ordering stay the same. There are two local schema optimizations.
* Writable open replaces the previous three-expression binding index inside the schema transaction. It keeps the name required by older readers. An older executable can read the new index through the singleton table, with the cost of extracting the header from the ledger. Tests reuse a previously prepared query across the change.
* The first large write can update the JSON constraint only on a recognized, empty queue inside the immediate write transaction. This preserves the table, column order, triggers and single-prepared-operation rule. Even a terminal row or another account's delivery defers this change. New installations start with the optimized checks. Unrecognized table definitions retain their existing checks.
* The new tests cover rollback of the schema change, writer guards, malformed JSON, the last byte of a large Unicode binding, short reads, truncated and extended comparisons, and an upgraded file read by the previous binary. Existing fault tests force an incremental write failure in each database and check that the original state survives.

## Near-limit uploads

The [interrupted checkpoint test](../../../web/scripts/sync-v2-sharing.mjs) drops a successful blob response and restarts the writer on its original directory. Each case verified one blob upload, one successful commit, no pending delivery, all 16,850 ordered IDs and the digest of every random memo on another installation. Each new fixture has different random content. The reference is the [Stage 6.3](stage-6.3.md#interrupted-private-checkpoint) build at `abffc4b7`.

| Create → upload → resume | Encrypted bytes | Upload peak, MiB | Resume peak, MiB |
| --- | ---: | ---: | ---: |
| 6.3 → 6.3 → 6.3, previous measurement | 52,210,338 | 1,638 | 1,567 |
| 6.4 → 6.4 → 6.4 | 52,210,433 | 1,389 | 1,250 |
| 6.3 → 6.3 → 6.4 | 52,210,619 | 1,636 | 1,188 |
| 6.4 → 6.4 → 6.3 | 52,210,504 | 1,323 | 1,031 |
| 6.3 → 6.4 → 6.3 | 52,210,389 | 1,027 | 1,250 |
| 6.3 → 6.4 → 6.4 | 52,210,296 | 1,026 | 1,169 |

The same-version peaks fell about 15% on the first pass and 20% after restart. In the last two rows, creating the budget ran in a separate process that peaked at 474 MiB. Each of those uploads starts from a fresh process and cannot be compared directly with the other first passes.

## Repeated saves on 50,000 transactions

Each run started fresh service processes, created and shared a synthetic budget, then added one transaction and cleared three existing rows per four saves. The owner received the edits. A final full read checked every edited transaction. Three pairs ran in current-first, previous-first and current-first order. All six completed.

| 32 saves, sampled peak RSS in MiB | Run 1 | Run 2 | Run 3 | Median | Max − min |
| --- | ---: | ---: | ---: | ---: | ---: |
| Owner, 6.3 | 1,003 | 1,223 | 1,075 | 1,075 | 220 |
| Owner, 6.4 | 830 | 867 | 801 | 830 | 66 |
| Editor, 6.3 | 933 | 978 | 977 | 977 | 45 |
| Editor, 6.4 | 900 | 948 | 976 | 948 | 76 |

The owner's median fell about 23%. The range across these three runs narrowed by about 70%. The editor's median fell about 3%, but the spread increased by 31 MiB. Three pairs are too few to predict the spread on other machines.

A separate 96-save run per build crossed three checkpoint boundaries and verified all saved IDs and statuses. The owner's peak went from 1,086 to 926 MiB. The editor went from 958 to 969 MiB. The p95 time from commit to the receiving service observing the change was 278 ms on 6.3 and 348 ms on 6.4. These runs overlapped other qualification work and each other. In a separate 20-save check with one engine at a time after the other suites finished, service receipt p95 went from 241 to 288 ms. Edit start to receipt went from 1,060 to 1,203 ms. These timings include the cost of streaming and sizing the ledger. Use the rendered tests below for foreground latency.

RSS was sampled on macOS with `ps -A -o pid=,rss=,command=` at roughly 100 ms intervals for saves and 80 ms for uploads. Samples were grouped by executable, process ID and fixture directory. The owner and editor samples include setup and final verification. The upload and restart peaks refer to the corresponding writer processes. The Worker, proxy, browser and other devices are excluded. Sampling can miss short spikes. Allocator retention, memory pressure and scheduling affect the results. The Rust development profile used optimization level 3 for the first-party service, core and transport crates.

## Review across platforms

Desktop, iOS, iPadOS and Android use the same core and bundled SQLite with incremental blob I/O. The command envelope, patch version, role checks, account separation and receipt fences are unchanged. This review covered the upgrade from an idle file, interruption after blob publication, upgrade with unsent work, rollback, and continued private sync on clients that predate sharing.

* The local sharing suite passed 20 cases each with live notifications off, shadowed, enabled and enabled with slow saves, plus a rollback rehearsal. Eight upgrade checks and 26 private, repair and preflight checks passed. They exercised the tagged and December clients as well as the previous local build. The Worker replayed objects of 52,428,799 and 52,428,800 bytes. Its boundary suite also tested oversized descriptors, incorrect lengths, checksums and recovery from an incomplete publication.
* The macOS Rust workspace passed 2,238 tests with ten ignored. The desktop host passed 12 with three ignored. The updater's executable-path check rejected a temporary symlink on the first attempt. Rerunning the same four test binaries from their real directory passed without disabling the check. The production desktop frontend built and the UI passed 1,824 tests with one skipped. The Worker passed 547 tests, nine state and delivery checks and the migration and sharing model checks.
* A network-disabled Linux ARM64 container passed 1,763 library tests with four ignored. Cross-compilation checks passed for the core on Windows MSVC and Linux x86-64, and for the Rust adapters on iOS ARM64 and Android x86-64.
* iPhone and iPad simulators each completed 724 tests with three skips and no failures. Each exchanged edits with the desktop service in a separate test. Android passed 915 JVM tests. The lifecycle and peer test passed on a newly created ARM64 emulator using a separate QA app ID.

### Foreground latency

The production frontend ran in headless Chromium. All 60 saves on a 50,000-row budget used one read and one patch on the observed window. Each scenario met the 1,000 ms commit and 2,000 ms end-to-end p95 targets. The existing-payee test also checked that the owner's bank match and original payee survived.

| Change | Accounts | Commit to visible p95, ms | Save start to visible p95, ms |
| --- | ---: | ---: | ---: |
| Edit a payee | 2 | 359 | 1,300 |
| Append | 2 | 390 | 1,345 |
| Append | 8 | 489 | 1,407 |

## Reproduction and limits

Use the [local engine build](stage-6.2.md#reproduction) and [interrupted upload commands](stage-6.3.md#reproduction) with the previous and current binaries. To exercise the empty-table upgrade and rollback together, also select the executable used to create the files.

```sh
unset URBUDGET_QA_URL SYNC_QA_CREATE SYNC_QA_RESUME
export SYNC_QA_LOCAL_BINARY="$CURRENT_BINARY" SYNC_QA_PREVIOUS="$PREVIOUS_BINARY"
SYNC_QA_ONLY="near-limit checkpoint" SYNC_QA_CREATE="$PREVIOUS_BINARY" SYNC_QA_RESUME="$PREVIOUS_BINARY" \
  node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture

for engine in "$CURRENT_BINARY" "$PREVIOUS_BINARY" "$PREVIOUS_BINARY" "$CURRENT_BINARY" "$CURRENT_BINARY" "$PREVIOUS_BINARY"
do
  SYNC_QA_LOCAL_BINARY="$engine" SYNC_QA_ONLY="timed saves" \
    node web/scripts/sync-v2-instances.mjs --sharing --live --measure-shared \
    --samples 32 --sharing-size 50000 --accounts 2 --discard-fixture
done
for engine in "$CURRENT_BINARY" "$PREVIOUS_BINARY"
do
  SYNC_QA_LOCAL_BINARY="$engine" SYNC_QA_ONLY="timed saves" \
    node web/scripts/sync-v2-instances.mjs --sharing --live --measure-shared \
    --samples 96 --sharing-size 50000 --accounts 2 --discard-fixture
done
```

Retain the [release gates](stage-6.md#release-blockers). A single upload still requires substantial memory and free space for the SQLite records. The new memory measurements used a Mac with temporary in-memory storage for the test clients. They do not measure disk latency, flash wear, battery use or survival under physical phone memory limits. Native Windows execution, installers, signed upgrades, real credential stores, backgrounding, hosted latency and cost, and independent review remain open.
