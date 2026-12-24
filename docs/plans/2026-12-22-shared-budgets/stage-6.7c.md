# Stage 6.7C · Verified confirmed history

23 December 2026 · [Implementation plan](stage-6.7.md) · [Earlier qualification](stage-6.7-qualification.md) · Local baseline `e35b9ece`

**Decision.** Keep file conversion disabled. The shared Rust core can read and verify the proposed format. Only the core unit-test binary contains the converter, writer and downgrade code. Desktop, mobile, the QA service and the maintenance tool cannot opt a file in. They still write storage protocols through 5 with writer 14, use the existing upload journal, and send the same requests. The Worker and deployed state are unchanged.

## What changed

* The [reader](../../../crates/urbudget-core/src/sync_storage/confirmed.rs) selects the layout under a SQLite snapshot. Old files still use their original checkpoint, receive suffix and compatibility marker. The new layout reserves storage 6, writer 15 and history body format 1. It keeps a single checkpoint. An unsupported version or mixed layout fails closed for sync. A supported history can be inspected read-only. Ordinary writable open refuses it before creating tables and rechecks under the initialization lock.
* The disposable converter renames the existing checkpoint table from `sync_binding_v2` to `sync_confirmed_checkpoint`. A statement compiled against the old name has to reprepare and fails. This resolves the stale checkpoint read found during qualification. A snapshot already open can still see its own older consistent state. It cannot commit against the new state. Downgrade materializes the exact current binding, restores the table name and retains the required storage and writer floors.
* A single head identifies the generation, original storage floor, full remote identity, checkpoint checksum, tip checksum, step count, page count, byte count, confirmed version and acknowledged revision. Ordered steps contain transaction upserts and writer changes, including changes where no visible row changed. The checksum chain covers the full checkpoint and the exact stored step bytes. It detects inconsistency. The existing sync engine still establishes whether a change is authorized.
* Cold reads validate the fences, schema, identity, ordered application, ledger constraints, continuity, byte totals and final tip. A real catch-up gap needs corresponding writer evidence. There can be at most 31 steps, 31 represented server pages and 8 MiB of step bodies. [Guards](../../../crates/urbudget-core/src/sync_storage/confirmed/guards.rs) protect existing tables from stale writers, keep accepted rows immutable and keep the old receive table empty. This prevents the old compatibility trigger from clearing a real gap.
* The [open register](../../../crates/urbudget-core/src/store/register.rs) builds a sorted vector of row offsets over the budget it already holds. It keeps validated usage totals and a proof for that connection. Warm lookup visits the selected rows in ledger order. An insertion can move offsets in the vector. The financial token, role, personal stamp, head, schema version, data version and connection write count are checked before reuse. A failed commit cannot advance the window. Another connection's write, a change and reversal, or reopening requires a fresh proof.
* [Test-only writes](../../../crates/urbudget-core/src/sync_storage/confirmed/writer.rs) use one immediate transaction. One receive can cover several pages and advances the financial revision once. One local confirmation can cover several earlier edits and advances the server version once. It leaves the financial rows and their revision untouched. Replacement uses a new generation, checks the full projection at a clean revision and preserves any required gap. A prepared or terminal journal or execution record prevents replacing the parent.
* Binding comparisons, writer lookups, status and scheduler probes, ordered history, library recovery and lifecycle checks use the storage adapter or explicitly refuse the new format. A handle from the current build opened before the change cannot detach or authorize retirement. Backup reuse across formats is refused. The [diagnostic](../../../web/scripts/sync-v2-state.mjs) asks the Rust QA executable for verified counters and rejects racing commits. The Stage 6.6 offline expansion command refuses the trial format.

## Upgrade and interruption evidence

The [disposable converter](../../../crates/urbudget-core/src/store/confirmed_trial.rs) verifies a SQLite backup, compares the connection change stamp and full state under the write lock and checks the result again before commit. Its eligibility checks reject pending delivery, edits, drafts, blocked or retired files, notices, real gaps, shared access, personal records, recovery and simulated library holds or jobs. The backup and library are test fixtures. Normal opens, read-only previews and probes never convert files.

The [tests](../../../crates/urbudget-core/src/store/confirmed_trial/cases.rs) compare full bindings, writer ownership and financial rows against full replay. The process-interruption matrix covers **24 exits** without unwinding. Each case checks SQLite integrity and reopens the committed state. Unfinished operations are retried.

| Operation | Interruption points |
| --- | --- |
| Upgrade and downgrade | After backup, schema change, checkpoint, fences and commit in each direction |
| Incoming append | After financial rows, history, head and commit |
| History rollover | After financial rows, checkpoint, history removal, head and commit |
| Local confirmation | After history, head, retiring the accepted prefix and commit, plus checkpoint replacement at rollover |

The local test saves three edits to the same row and confirms the first two together. The second value is confirmed and the third stays visible and queued. A separate test fills the 31-page window, exits during local rollover, reopens and retries the final confirmation. It verifies the new generation, unchanged financial revision, empty queue and clean downgrade. This exercises the storage boundary with real ordered edits. Stage 6.7D still needs to connect an actual frozen request, its receipt and the library sequence.

Other checks cover disk full, concurrent writes and lock contention, exact and over-limit bodies and page counts, insertion order, writer-only changes, stale cursors, malformed or missing records, mismatched versions, dropped guards, rollback of a structural replacement, reopening a backup independently, and safe refusal of incompatible work.

**Older apps.** Local 6.4, 6.5, 6.6 and 6.7A/B services each held a synthetic private budget open during upgrade. A previously prepared SQL statement failed, a stale edit left the database change stamp and diagnostic unchanged, and cold open required an update. After downgrade, each service reopened and synced a new edit to a current peer. An already-open 6.6 service surfaced SQLite's missing-table message instead of the normal update prompt. Future rollout must coordinate old sessions and provide a usable reopen path. This test does not establish safe in-place conversion while arbitrary app versions are running.

## What scales with the change

The isolated, optimized core fixture ran in three fresh processes on macOS ARM64. Each size uses a fixed set of account and category references, a private budget, one earlier receive and eight subsequent single-row memo pages, including repeated values. All eight warm commits include selection, local validation, history append, SQLite commit and window maintenance. Independent full replay after every commit is outside the timed region. The counter asserts zero cold history reads during the warm operations. The same fixture runs the installed receive suffix for comparison.

| Transactions | First verified lookup, Rust bytes allocated | Retained index bytes | Rust bytes allocated for eight warm updates | Largest warm update, bytes | Median warm time for eight, installed / trial |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 500 | 476,223 | 4,248 | 161,083 | 22,972 | 7.15 / 4.56 ms |
| 5,000 | 5,220,077 | 40,248 | 161,083 | 22,972 | 6.82 / 5.01 ms |
| 50,000 | 44,059,605 | 400,248 | 161,083 | 22,972 | 12.22 / 6.08 ms |

The allocation totals repeated exactly. Growth for the warm sequence was **0 bytes** against the proposed 64 KiB allowance. First lookup includes verification and index construction over an already loaded budget. It took a median 120 ms at 50,000 rows. The retained index is the vector capacity in bytes. The allocation figures are cumulative requests to the Rust allocator and exclude SQLite. They do not measure peak or resident memory. Timings are descriptive because other suites ran concurrently.

Both paths wrote 164,832 bytes of SQLite WAL for the eight saves at each size. Compacting the installed suffix added 10,744,960 bytes at 50,000 rows. Median conversion and downgrade times at this size were 1,025 and 1,973 ms including backup verification. A restart, invalidated proof, migration or full checkpoint still requires work proportional to ledger size. The cost of the reference data and the changed rows also matters. This fixture establishes bounded extra allocation for a warm private receive. It does not establish it for an outgoing publication, a large shared writer map or an arbitrary structural edit.

## Current application path

The installed path was exercised separately with local service processes and synthetic accounts. At both 5,000 and 50,000 transactions the mixed script passed private restarts, a dropped response, a 513-edit offline queue and alternating owner and editor work with private fields. Seven of 15 private rounds qualified for the existing comparison publisher at each size. All publications still used the existing engine. The outgoing path still uses full writer and wire-size evidence. No cached size can authorize publication in this stage.

The [96-save workload](../../../web/scripts/sync-v2-qualification.mjs) used two fresh device processes for each direction and a 50,000-row shared budget. Every fourth save inserted a transaction. The other saves cleared one transaction. Values below are MiB. Live memory combines Rust and SQLite after the first save. RSS is sampled at all 96 save boundaries. Setup and final full verification are excluded.

| Role | Live range | Last live | Rust high | SQLite high | Highest sampled RSS | Last RSS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Editor sending | 21.33–23.14 | 21.39 | 92.4 | 123.3 | 767.0 | 336.6 |
| Owner receiving | 26.20–35.38 | 26.23 | 111.3 | 111.4 | 753.7 | 228.3 |
| Owner sending | 21.35–23.66 | 21.41 | 106.5 | 111.7 | 1,014.1 | 718.8 |
| Editor receiving | 22.26–32.69 | 23.63 | 108.2 | 103.4 | 299.8 | 299.8 |

The live ranges were close to the [previous qualification](stage-6.7-qualification.md#memory-and-latency). Resident memory remains highly variable. In particular, the owner receiving peaked at 753.7 MiB here and 405.0 MiB in the earlier sample, while the owner sending peaked lower than the earlier 1,130.4 MiB. Sampled RSS can miss short peaks and includes more than Rust and SQLite. The warm reader result alone cannot predict memory pressure in a real app.

## Platform review

| Area | Local evidence |
| --- | --- |
| macOS ARM64 | 2,276 workspace tests passed and 13 ignored. Tauri passed 12 and ignored three. The desktop frontend built. The UI suite passed 1,824 with one skipped on rerun. The initial run reported a React callback after its test window closed. The isolated 31-test file and full four-worker rerun passed without changing the UI. |
| Linux ARM64 | In the network-disabled container, 1,407 core, 389 service and three transport tests passed. Seven were ignored. The final core run includes the last local rollover test. |
| Windows and Linux x86-64 | Rust core target checks passed. Windows MSVC was compile-checked only. Native Windows file locking, packaging and crash recovery remain untested. |
| Android | 915 JVM tests passed. The ARM64 emulator completed the local sharing exchange and the x86-64 Rust adapter compiled. |
| iPhone and iPad | Each simulator reported 724 tests including three skipped and zero failures. Both completed separate local peer tests. The physical iOS Rust target compiled. |
| Web and local Worker | TypeScript and 547 web tests passed, plus ten delivery and diagnostic tests, strings and the local model review. All 22 sharing scenarios passed in each of live-off, shadow, live and delayed-save modes. Rollback, legacy clients, preflight recovery and replay of 52,428,799 and 52,428,800 bytes passed. |
| Ordered sync and compatibility | 133 structural, action, order, execution, decision and atomic checks passed, plus eight tagged upgrade checks. Household coverage included the December and tagged clients. |

The installed-format clients exercised normal application paths. Only disposable unit-test files exercised the new writer. The earlier services tested their version fences against that format.

After other suites finished, local Chromium ran the desktop build against a loopback Worker. Each scenario used 50,000 transactions and 20 samples, required incremental updates and enforced both timing targets. All three passed. Earlier runs showed substantial timing variability, so these samples establish a local pass only.

| Scenario | p95 commit to paint | p95 save to paint |
| --- | ---: | ---: |
| Edit existing, two accounts | 98 ms | 906 ms |
| Insert, two accounts | 163 ms | 991 ms |
| Insert, eight accounts | 224 ms | 1,061 ms |
| Target | 1,000 ms | 2,000 ms |

## Reproduction

Use the locked dependencies and local caches. Run the allocation fixture by itself so other unit tests cannot contribute to its process-wide counter.

```sh
export CARGO_NET_OFFLINE=true npm_config_offline=true WRANGLER_SEND_METRICS=false
unset URBUDGET_QA_URL
cargo test --locked --offline --manifest-path crates/Cargo.toml \
  -p urbudget-core --lib store::confirmed_trial -- --nocapture
cargo test --locked --offline --manifest-path crates/Cargo.toml \
  -p urbudget-core --features history-allocations --lib \
  --config 'profile.test.package.urbudget-core.opt-level=3' \
  store::confirmed_trial::cases::replay_cost -- --ignored --exact --nocapture
node --test web/scripts/sync-v2-state.test.mjs
```

The [local service recipes](stage-6.7-qualification.md#reproduction) cover the optional mixed, rendered, long-running and previous-binary cases. Use the current QA executable for `SYNC_QA_LOCAL_BINARY` and the first Cargo command's unit-test executable for `SYNC_QA_TRIAL`. All conversion targets must be disposable. The `confirmed-counters` QA command only reads verified history. There is no app migration switch.

## Next decision

Proceed with [6.7D](stage-6.7.md#67d--connect-freeze-retry-receipt-and-compaction) in disposable tests. Pin the verified generation and tip to one exact upload and its execution proof. Exercise missing replies, receipts after a later edit, rejected delivery, real gaps and compaction under that pin. Keep the existing reader and version 1 recovery until all older work has settled.

Before enabling conversion, coordinate actual library operations and old sessions, verify backup retention and restoration on devices, test native Windows and physical mobile storage failure, and qualify shared access and personal state separately. A process exit tests transaction recovery. It cannot establish durability through power loss on every filesystem.
