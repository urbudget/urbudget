# Automatic sync and the shared Rust executor

21 December 2026 · [Protocol](../../../../web/SYNC_V2.md) · [Previous structural fixes](implementation.md) · [Rust regression tests](../../../../crates/urbudget-core/tests/atomic_operations.rs)

One save has one ID, one receipt and one Undo step. It can contain several independent operations. For example, if a phone changes a memo and moves money, then a laptop changes the memo, Undo on the phone can reverse the move while preserving the laptop's memo. Both sides of the move succeed or fail together. Clients need no conflict dialog.

## Where each decision lives

1. **Record the edit.** The [command boundary](../../../../crates/urbudget-core/src/commands.rs) passes typed commands to the [writer](../../../../crates/urbudget-core/src/ordered_edits/actions/writer.rs). A sparse transaction edit distinguishes an omitted field from an explicit set, including a set to the current value. An empty form does nothing. A relative move, an absolute assignment, a category replacement and a schedule advance carry different instructions. Generated rows, some compound workflows and full-record updates still use comparisons of normalized records to derive field writes. Those comparisons cannot represent a deliberate equal-value assignment without explicit field information.
2. **Execute once per position in the order.** The [store](../../../../crates/urbudget-core/src/ordered_edits.rs) executes the proposed save on its original revision before committing it locally. The [executor](../../../../crates/urbudget-core/src/ordered_edits/actions.rs) supplies the resulting changes, inverse and ownership information. [Publication](../../../../crates/urbudget-services/src/cloud/v2.rs) and [catch-up](../../../../crates/urbudget-services/src/cloud/v2/read.rs) use `Store::execute_page` to replay at the server position. A failed page cannot advance the writer checkpoint. A stale category replacement can be superseded. Invalid arithmetic or corrupt schedule data aborts the page. The Worker orders encrypted saves. A WebSocket notification prompts a fetch.
3. **Guard Undo and Redo.** The [history planner](../../../../crates/urbudget-core/src/ordered_edits/actions/history.rs) matches the inverse against execution groups from the queued save or its recorded outcome. It tests ownership against a common parent and reverses groups in reverse order. Later writes to the same field win, even when the value is identical. Missing, overlapping or ambiguous evidence keeps a single conservative guard. This can skip an entire Undo. Older snapshots cannot reconstruct a missing writer ID.
4. **Recover deterministically.** [SQLite delivery state](../../../../crates/urbudget-core/src/sync_storage.rs) retains the frozen request across restarts and unknown outcomes. A confirmed rejection, a contiguous receipt and a receipt beyond a gap have distinct transitions. A contradictory receipt cannot discard local work. Local deletion metadata and a partial index let ordinary creates avoid replaying the entire queue. Matching deletions and older entries with unknown history still require replay.
5. **Explain the result.** The [read-only diagnostic](../../../../web/scripts/sync-v2-state.mjs) shows the queue, prepared request, applied cursor, next step and recent outcomes. Pass an edit ID to isolate a save. Inspect operation ordinals, counts, reason codes and writer IDs without printing private row paths, transaction values or recovery payloads. A provisional trace describes what the sender expected before catch-up. It stays marked provisional even after the applied cursor advances. The local database and raw traces remain sensitive.
6. **Check results independently.** Three SQLite writers produce 72 commands. A separate model computes amounts and ownership for absolute sets, relative moves, memos and payees in 32 deterministic server orders. Each run varies page boundaries, redelivers an ID within a page and serializes checkpoints. A failure prints a reduced history. The model covers these four decisions. Dedicated cases cover structural conversions, imports, schedules, Undo, receipt recovery and invalid pages.

## Reproduce locally

Run from the repository root with the Rust and Node dependencies installed. Use a test database for diagnostics.

```sh
cargo test --locked --manifest-path crates/Cargo.toml --workspace --features urbudget-core/test-support --no-fail-fast
cargo test --offline --locked --manifest-path crates/Cargo.toml -p urbudget-core --features test-support --test atomic_operations offline_queue_creation_cost -- --ignored --nocapture
cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa
node --test web/scripts/sync-v2-state.test.mjs
node web/scripts/sync-v2-checks.mjs --structural
node web/scripts/sync-v2-instances.mjs --live
node web/scripts/sync-v2-state.mjs /path/to/budget.sqlite3 [edit-id]
```

The [CI workflow](../../../../.github/workflows/sync-v2.yml) lists the remaining combinations of ordered actions, snapshots and delivery modes.

### Offline creation cost

Each cell is a single debug-build measurement in milliseconds on the same Mac. The benchmark seeds synthetic pending saves, reopens the database and times one new transaction with no matching deletion. Setup, network delivery, history replay and older queues are outside the measurement.

| Queued saves | Before index | Final run |
| ---: | ---: | ---: |
| 1 | 1.31 | 0.90 |
| 1,000 | 11.50 | 0.91 |
| 10,000 | 96.16 | 1.19 |

### Local verification

| Surface | Result |
| --- | --- |
| Rust workspace on macOS | 2,102 passed. Five timing tests ignored in the standard run. Offline creation timing ran separately. |
| Linux ARM64 | 1,396 passed across the core library and four sync suites in an offline container. Three timing tests ignored. |
| x86-64 Linux GNU and Windows MSVC | Core and test targets type-checked. No native Windows execution or platform packaging. |
| Android | 877 unit tests passed. Both debug native libraries built. The emulator passed the lifecycle test with a local Worker. |
| iPhone and iPad simulators | Each suite reported 703 tests with two workload checks skipped and zero failures. |
| Desktop and web | 1,774 UI tests passed, one skipped. 12 macOS host tests passed, three ignored. 469 Worker tests passed. Both TypeScript checks passed. |
| Independent local Rust clients | 100 structural, 48 atomic, 58 action, 28 ordering and six field or evidence cases passed. 15 live WebSocket checks, two upgrade cases and the local Worker protocol harness passed. Bank claim replay produced identical budgets and writer maps across page cuts. |
| Recovery and pacing | 20 preflight, four batching, four HTTP fallback, two legacy migration and ten device approval or recovery scenarios passed. These counts include setup checks repeated in different modes. |
| Stress and recovery | All 35 checks passed. The three clients retained all 900 independent edits and converged on a snapshot containing 50,000 additional transactions. Lost responses, subscription changes, restore races and key resets also passed. |
| Diagnostics | Redaction, historical queue formats and provisional traces passed the Node test. A read-only check matched 93 individual edit lookups to the retained summaries across 24 synthetic SQLite stores. |
| Transport | Cargo dependency trees excluded the core and services on macOS, iOS simulator, both Android architectures, both Linux architectures and Windows. |

## Compatibility and rollout

Save formats 1 through 4 retain their replay rules. Ordinary saves still use format 4. Independently guarded multi-operation history and new category replacements use format 5. The local SQLite writer floor is 12. Unsupported clients must preserve queued work and stop at an unreadable save. Disabling notifications leaves the stored format unchanged.

Distribute compatible readers before enabling format 5 writes on shared streams. Verify the Windows CI job, physical mobile background and resume behavior, and a hosted mixed-version upgrade with pending edits before rollout. The local multi-client runs used separate processes on a Mac. Production flags and services were unchanged.
