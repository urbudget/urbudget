# Qualification before Stage 6.7C

23 December 2026 · [Implementation plan](stage-6.7.md) · [6.7A and 6.7B baseline](stage-6.7ab.md)

**Decision.** Keep the reduced sharing cost. Proceed with a reader behind tests and keep file conversion disabled. Eight saves on a 50,000-row ledger wrote 165 kB to SQLite's write-ahead log. Collapsing those changes back into one checkpoint added 10.7 MB. Avoiding repeated replacements is worth investigating. The experimental reader is too slow for interactive use, and a legacy connection can still read stale ancestry.

## What changes in the apps

A shared save used to filter the candidate once for replay and again for transmission. [Publication](../../../crates/urbudget-core/src/ordered_edits/effects.rs) now keeps the visible rows and writers it verified. The [wire accessor](../../../crates/urbudget-core/src/ordered_edits.rs) returns that same projection for a delta or a full checkpoint. If every field is visible, it borrows the candidate. Writer filtering still runs independently. The owner keeps the complete candidate and original execution evidence.

The authoritative publisher, format versions, receipts, upload journal, service calls and Worker protocol are unchanged. The limited publisher still runs only in comparison tests. Both the allocator and the file converter are separate from app builds.

## Memory and latency

The [allocation regression test](../../../crates/urbudget-core/tests/register_memory.rs) uses a personal field on every tenth transaction. At 50,000 rows, resolving one repeated shared memo fell from 72,783,032 to 56,361,996 cumulative Rust allocation bytes, down 22.6%. The test requires exactly two filtered ledger copies, the parent and the result. It checks that the sender retains the personal field and the upload omits it. [Shared upload tests](../../../crates/urbudget-core/tests/shared_uploads.rs) compare the actual received delta with the checkpoint-only result.

Three paired runs of the optimized core fixture used fresh processes and alternating order. The allocation result repeated exactly. Median shared memo resolution went from 60.0 to 51.9 ms. Median CPU for the whole executable was essentially unchanged at 5.44 versus 5.43 seconds. Peak RSS was also similar. This is a narrower saving than a whole-cycle memory reduction.

| Pair | First build | 6.7A/B CPU s | Current CPU s | 6.7A/B peak MiB | Current peak MiB |
| --- | --- | ---: | ---: | ---: | ---: |
| 1 | 6.7A/B | 5.25 | 5.42 | 449.4 | 449.6 |
| 2 | Current | 5.44 | 5.43 | 447.6 | 449.6 |
| 3 | 6.7A/B | 5.64 | 5.58 | 449.2 | 448.7 |

CPU is user plus system time from macOS `/usr/bin/time -l`. The executable includes setup, private and shared saves, retries, direction changes, acceptance and verification. Load varied during this pass. Individual phase timings are indicative.

The [profiling device](../../../crates/urbudget-services/examples/sync_memory_qa.rs) records Rust allocations and deallocations plus SQLite's process counters. The [workload](../../../web/scripts/sync-v2-qualification.mjs) uses two fresh service processes, 50,000 transactions, one insertion every fourth save and single-row clears otherwise. Both directions run for 96 saves, including checkpoint boundaries. The driver waits for outstanding sync calls before measuring live memory. In an earlier run the receiver had already applied the edit while the sender still held 104 MB of SQLite working memory. A fixed delay can mistake that work for retained memory.

All values are MiB. Live memory combines Rust and SQLite counters after warm-up. RSS covers the 96 saves and excludes setup and final whole-budget verification.

| Device | Live range | Live after last save | Rust high | SQLite high | Highest sampled RSS | Last save RSS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Editor sending | 21.33–23.14 | 21.39 | 92.4 | 123.3 | 794.1 | 352.8 |
| Owner receiving | 26.20–35.38 | 26.23 | 111.3 | 106.1 | 405.0 | 355.0 |
| Owner sending | 21.33–23.54 | 21.41 | 106.4 | 107.9 | 1,130.4 | 650.6 |
| Editor receiving | 22.26–32.69 | 23.63 | 108.2 | 111.1 | 295.7 | 220.3 |

These RSS values are samples at save boundaries. Short spikes between samples can be higher. Rust and SQLite peaks can occur at different times. Their counters exclude allocator caches, stacks and other process mappings. The live-memory check allows 4 MiB beyond the second save plus 16 KiB per save for cache growth, rows and writer records. Physical device limits require separate qualification.

The long runs showed substantial resident-memory variability. A macOS memory map from a separate editor diagnostic showed about 306 MiB resident in empty large-allocation regions. An earlier 96-save owner run reached 1,091 MiB and finished at 516 MiB. The live counters stayed small between saves. Forcing allocator relief on macOS and trying a different SQLite update statement gave no reliable improvement. Neither experiment is in the application. Full-ledger reconstruction, checkpoint serialization and SQLite work still put memory-constrained devices at risk. The repeated shared memo serialized 10,539,639 bytes of binding data during settlement. The first memo after an incoming edit serialized 21,079,262 bytes across compaction and settlement.

### Foreground timing

The production desktop frontend ran in local Chromium on 50,000 transactions. Each cell gives p95 milliseconds from commit to paint and from save to paint, respectively. Targets are 1,000 and 2,000 ms. Each scenario used 20 saves. The first pass overlapped stress tests. The repeat ran after the other qualification suites stopped. This remained a shared host.

| Current app | First pass | Repeat |
| --- | ---: | ---: |
| Edit a payee, two accounts | 518 / 1,856 | 176 / 1,101 |
| Insert, two accounts | 885 / 2,347 | 904 / 2,691 |
| Insert, eight accounts | 1,202 / 2,786 | 281 / 1,157 |

Both initial insertion cases missed the end-to-end target. In the two-account repeat four saves took over two seconds, including two where the receiving window painted in about 200 ms after commit. During the eight-account setup the one-minute system load exceeded 100 on 14 logical CPUs. There were no full register reloads. Each save used one native read and one incremental patch.

A separate back-to-back two-account insertion comparison measured 153 / 991 ms for 6.7A/B and 154 / 1,006 ms for the current build. The observed variation warrants controlled hardware measurements before release. A passing repeat does not cancel a missed target.

## Workloads and recovery

All data was synthetic. The two-service workload ran with 5,000 and 50,000 transactions on a local Worker. The second private client used the 6.6 service. Both sizes produced the same results.

* Seven of 15 private rounds ran the limited comparison. These were the seven single memo writes, including a repeated value and alternating devices. Undo, Redo, a payee edit, insertion, amount with split, 128-row clearing, a two-row save and a bank text import used the full path. Each round produced one upload. The two ledgers agreed after every round. This deliberately memo-heavy mix cannot establish real-world eligibility.
* The offline queue crossed 0, 1, 511, 512 and 513 authored revisions. The last edit revisited the first row. After restarting, losing the first commit reply and restarting again, exactly two commits had succeeded. The test checked all 512 final memos and both devices' pending indicators.
* A shared owner and editor alternated eight writes to a row with imported data, applied a bulk change and then edited different rows concurrently. The owner retained private fields. The editor saw shared bank-match IDs while bank connections, imported text, assistant notes and imported-message IDs remained private.

## Test-only migration

The [converter](../../../crates/urbudget-core/src/store/confirmed_trial.rs) is compiled only in core unit tests. Its storage 6 and writer 15 are experimental values. It handles clean private files and contiguous, synthetic incoming memo saves. It does full validation on each read. The step stores the resolved page, and the next version and revision follow from the single-save rule. This narrow representation cannot encode general local acknowledgements or remote jumps.

1. Verify a temporary SQLite backup. Acquire an immediate transaction, check for intervening commits on the same connection and verify the complete binding and financial projection again. Defer for drafts, queued work, either receipt state, blocking, retirement, personal or shared records, notices, gaps and recovery files. The fixture supplies the external hold, job and delivery flags.
2. Materialize the verified receive suffix using the current reader. Replace it with one checkpoint and a versioned head, install write guards on every table and raise the reader version in the same transaction. Validate the result before committing.
3. On reopen verify the generation, checkpoint including identity, consecutive steps, checksums, byte and count limits, current version and acknowledged revision. Replay actual pages with the existing interpreter and compare the full result with financial rows. Checksums detect inconsistency and confer no authority.
4. Append the financial change, receipt of the incoming version and history atomically. A save with an unchanged memo can still change the writer. Keep at most 31 steps and 8 MiB of history. The next step beyond either limit replaces the checkpoint in a new generation.
5. Downgrade from the materialized tip. Remove only trial tables and guards and restore the previous storage version. Verify the legacy binding including writers, financial rows and revision. A backup from the start of conversion cannot substitute for the current tip.

The [crash matrix](../../../crates/urbudget-core/src/store/confirmed_trial/cases.rs) exited a child process without unwinding at 19 points. Each case checked SQLite integrity, reopened twice, required the exact before or after state, retried only an uncommitted action and finally opened the legacy file. Other cases cover an aborted insert, an actual SQLite disk-full error via a page limit, competing writers, a change followed by a reversal during backup, stale or damaged history, unknown formats, missing guards and limits. This is process-exit recovery on disposable files. It does not simulate loss of storage power.

| Operation | Interruption points |
| --- | --- |
| Convert and downgrade | Backup, schema, checkpoint, guards with version, after commit in each direction |
| Append | Financial rows, history, head, after commit |
| Compact | Financial rows, checkpoint, history removal, head, after commit |

### Cost of eight confirmed updates

The reference received the same eight saves through its warm register path. After every save the test compared complete bindings, including identity, revision, version and writers. The trial deliberately rebuilt and verified the entire state before and after each transaction. Values below are medians of three optimized runs. A separate reference compaction measured the extra writes needed to replace the checkpoint. WAL length measures logical log traffic with automatic checkpointing disabled. It does not estimate physical flash writes.

| Rows | Live receive ms | Trial receive ms | Live WAL bytes | Trial WAL bytes | Additional reference compaction bytes |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 500 | 13.8 | 132.4 | 164,832 | 164,832 | 127,720 |
| 5,000 | 17.6 | 667.1 | 164,832 | 164,832 | 1,087,680 |
| 50,000 | 139.6 | 7,587.5 | 164,832 | 164,832 | 10,744,960 |

This comparison measures the existing incoming path and the correctness prototype. An incremental outgoing receipt has yet to demonstrate equivalent savings. The next test should hold a validated parent across saves, apply only the touched rows, invalidate on any outside change and measure preparation through acknowledgement, including the cost of the cache.

## Platform and upgrade review

* macOS passed 2,269 workspace tests with 13 ignored, plus 12 Tauri tests with three ignored. The desktop release frontend built and passed 1,824 UI tests with one skipped. The web checks passed 547 tests and the delivery and state suites passed nine. The string and plan consistency checks passed.
* Linux ARM64 passed 1,792 core, service and transport library tests with seven ignored in a network-disabled container. All seven migration tests passed again on Linux after adding the backup race check. The core compiled for x86-64 Linux and Windows MSVC. The Windows desktop runtime was unavailable.
* Android passed 915 JVM tests. Each iPhone and iPad simulator suite reported 724 tests with three skipped and zero failures. Both simulators and the Android ARM64 emulator completed the local sharing exchange. The physical iOS and x86-64 Android Rust targets compiled.
* The Worker passed all 22 sharing cases in each of live-off, shadow, live and delayed-save modes, plus rollback. The six edit suites passed 133 checks (25 structural, 29 actions, 14 ordered, 21 execution, 28 decision and 16 atomic). Eight tagged-client upgrade checks brought the total to 141. Legacy, live-off, shadow and preflight contributed 26 further cases. Local object storage replayed 50 MiB and one byte below it, and preparation refused one byte over.
* On disposable private budgets, 6.4, 6.5, 6.6 and 6.7A/B service executables rejected stale edits and cold opens during conversion. After downgrade each reopened its file and synced a new edit to a current peer. Tagged and December clients ran separately in the household compatibility cases. None of these checks enabled history conversion in an app.

**Stage C follow-up.** [The new reader and conversion trial](stage-6.7c.md) invalidate the stale SQL described below. An already-open older service can see a raw SQLite error. Close old sessions before considering any future rollout.

**Original compatibility finding.** Fresh legacy opens and the scheduler probe reject the newer format. The test also keeps a pre-conversion handle open through the first append. A raw binding read through that handle returns the earlier checkpoint, even though every attempted write is fenced. A trigger protects writes only. Quiesce other connections before conversion and invalidate open handles on any generation change. Route header, writer lookup, equality, history, status, reset, recovery and maintenance reads through a common adapter. Review [sync storage](../../../crates/urbudget-core/src/sync_storage.rs), [ordered history](../../../crates/urbudget-core/src/ordered_edits.rs), [store reconciliation](../../../crates/urbudget-core/src/store.rs) and [library recovery](../../../crates/urbudget-core/src/budgets.rs) together. No direct native UI queries of the affected tables were found.

**Before enabling conversion.** Prove a warm reader against the full reference with bounded allocations. Connect real library holds and delivery slots, backup retention and restoration. Exercise prepared operations, local receipt confirmation without advancing the financial revision, revocation and shared ancestry on the new representation. Repeat crash tests across the account and budget databases. Qualify native Windows and physical mobile memory, background suspension and power loss separately. Hosted and production behavior remain outside this local pass.

## Reproduction

Use a local checkout with the locked dependencies and build tools cached. Keep the real service and the measurement device separate. The ordinary QA device has no allocator hooks.

```sh
export CARGO_NET_OFFLINE=true npm_config_offline=true WRANGLER_SEND_METRICS=false
unset URBUDGET_QA_URL
cargo test --locked --offline --manifest-path crates/Cargo.toml \
  -p urbudget-core --lib store::confirmed_trial -- --nocapture
cargo test --locked --offline --manifest-path crates/Cargo.toml \
  -p urbudget-core --lib --config 'profile.test.package.urbudget-core.opt-level=3' \
  store::confirmed_trial::cases::replay_cost -- --ignored --exact --nocapture
cargo build --locked --offline --manifest-path crates/Cargo.toml \
  -p urbudget-services --features keyring --example sync_qa --example sync_memory_qa \
  --config 'profile.dev.package.urbudget-core.opt-level=3' \
  --config 'profile.dev.package.urbudget-services.opt-level=3' \
  --config 'profile.dev.package.urbudget-sync-transport.opt-level=3'
```

For the [registration and publication profiles](stage-6.7ab.md#reproduction), use the same optimization settings on both revisions. The process sampler below requires a local `ps` with RSS in KiB. Set `SYNC_QA_PREVIOUS` to the absolute path to a saved 6.6 QA executable.

```sh
for owner in 0 1
do
  SYNC_QA_MEASURE_MEMORY=1 SYNC_QA_OWNER_WRITES="$owner" \
    SYNC_QA_REQUIRE_SUFFIX=1 SYNC_QA_ONLY="timed saves" \
    SYNC_QA_LOCAL_BINARY="$PWD/crates/target/debug/examples/sync_memory_qa" \
    node web/scripts/sync-v2-instances.mjs --sharing --live --measure-shared \
    --samples 96 --sharing-size 50000 --accounts 2 --discard-fixture
done
for size in 5000 50000
do
  SYNC_QA_ONLY="mixed workload" SYNC_QA_COMPARE_MEMO=1 \
    node web/scripts/sync-v2-instances.mjs --sharing --live \
    --sharing-size "$size" --discard-fixture
done
```

For the rendered pass, set `SYNC_QA_CHROMIUM` to the installed headless Chromium executable. Run `node web/scripts/sync-v2-instances.mjs --sharing --rendered --samples 20 --enforce-targets --require-deltas --accounts 2 --sharing-size 50000 --discard-fixture`. Repeat with `--edit-existing`, then use eight accounts for the insertion case.

For the old-service trial, set `SYNC_QA_TRIAL` to the absolute core unit-test executable printed by the first Cargo command and `SYNC_QA_PREVIOUS` to each earlier QA service in turn. Use `SYNC_QA_ONLY="confirmed history trial" node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture`. The ignored driver test requires both the disposable device directory and a matching per-run random budget marker. There is no app command for conversion.
