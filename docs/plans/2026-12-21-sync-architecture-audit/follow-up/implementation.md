# Automatic sync after the structural edit fixes

21 December 2026 · [Original findings](README.md) · [Protocol](../../../../web/SYNC_V2.md) · [Integration cases](../../../../web/scripts/sync-v2-structural.mjs) · [Rust regressions](../../../../crates/urbudget-core/tests/atomic_operations.rs)

## Execution model

1. The [shared command boundary](../../../../crates/urbudget-core/src/commands.rs) records each step before a save becomes a single UI patch. The [writer](../../../../crates/urbudget-core/src/ordered_edits/actions/writer.rs) records structural operations and field edits separately. Generated IDs, choices and history timestamps travel with the operation.
2. The [store](../../../../crates/urbudget-core/src/ordered_edits.rs) executes the resolved save on the original revision and verifies the proposed budget before writing SQLite. The [same engine](../../../../crates/urbudget-core/src/ordered_edits/actions.rs) applies it at its position in server order. The Worker stores encrypted data and notifies clients. It does not calculate allocations or reconcile transactions.
3. Retries reuse the sealed request. An enrolled [recovery draft](../../../../crates/urbudget-core/src/store.rs) stores the interrupted save, base revision, budget ID and patch. Restore verifies the candidate against the original operations. History uses a guarded inverse for a published save. Undo of an unpublished tail can withdraw the save locally.
4. A save stays one receipt and one Undo step. Independent operations have independent guards. An invalidated operation cannot take ownership of fields it failed to write. An accepted same-value write still owns its field. Changes to the same field follow server order.
5. The regression suites check final amounts, memberships, ownership, history, schedule dates, queue drainage and publication of the next unrelated purchase. Agreement between clients alone is insufficient.

## What changed for each finding

| Finding | Rule enforced by the engine | Verification |
| --- | --- | --- |
| Duplicate schedule or bank creation | A creation only fills an absent identity. A stale creator cannot revive a deleted row. Deliberate re-entry after observing deletion is allowed. Initial bank lines have stable identities across devices. | A corrected $13.50 expense kept its clear and memo. A bank memo and another client's subsequent category change survived together. |
| Category replacement | [Replace the source once](../../../../crates/urbudget-core/src/category_replace.rs), transferring its current allocations, references and history to the current destination. An unavailable source cannot be spent twice. | One $120 source contributed $120 total. Two sources contributed $190. An independent $25 move and $120 replacement produced $145 in both orders. A purchase added by a peer followed its category. |
| Transfer conversion | The [transaction form](../../../../crates/urbudget-core/src/ordered_edits/actions/structural.rs) changes together with its required lines, destination and dependent status. Within a form, edits still target individual keyed lines. | Both upload orders ended with the last conversion, no blocked uploads and the next purchase visible to an observer. |
| Recovery | A current draft uses the same save ID and commands. Old patch-only drafts retain absolute-cell semantics. Independent raw cell sets and transaction inserts have separate guards. | A synthetic SQLite failure preserved a new purchase and a relative $30 move. $100 less $20 and $30 left $50. The journal matched the original draft action. |
| Schedule progression | A catch-up can advance a covered prefix of the same recurrence. An explicit date change has its own meaning. | October and November posted once each. The next date stayed December 10 in either order. A deliberate date reset survived a stale catch-up. |
| Manual clear | The source status follows its account generation. Reconciliation remains guarded by the posting facts. | A combined transaction form and a separate status command kept the same clear and memo when a competing split deletion was blocked. |

## Verification on 21 December 2026

| Check | Result |
| --- | --- |
| Structural matrix | All 96 passed. Each mode ran the same 24 cases. Both action pages and snapshots passed with live notifications enabled and disabled. |
| Windows and Linux | The Rust core and test targets passed cross-target type checking for x86-64 Windows MSVC and Linux GNU. These checks used external SQLite bindings and did not link or run native binaries. |
| Rust workspace including native bridges and transport | 2,094 passed, four timing benchmarks ignored. Includes 95 focused sync checks. |
| Existing three-client suites | 48 atomic, 58 action and 28 ordering checks passed across their supported modes. |
| WebSocket and Worker | 15 automatic delivery checks passed. Protocol harness passed. Worker type check and all 469 tests passed. |
| Desktop | TypeScript passed. 1,774 UI tests passed and one skipped. On macOS 12 native host tests passed and three benchmarks were ignored. |
| Android | Both debug native libraries built. All 877 unit tests passed. An API 37 emulator passed the opt-in lifecycle instrumentation test with the local Worker. |
| Apple | iPhone and iPad simulators each ran 703 tests with two skips and zero failures. |
| Dependency isolation | The transport graph had no dependency on services or the budgeting engine for all five targets. |

An initial parallel Worker run failed during fixture setup. The seven existing suites passed when run sequentially. The structural matrix uses three macOS-native clients against an isolated local Worker. It does not constitute a separate end-to-end matrix on each OS.

The desktop test run also exposed a shared module that eagerly read a missing mock export. [The native call](../../../../desktop/src/engineCall.ts) is now independent of the UI bridge, so the same runtime method is available to cloud and import clients.

## Reproduce from the repository root

Use the normal project dependencies. Run the local Worker commands sequentially. They use disposable synthetic accounts and independent native client processes. The structural tests control upload order explicitly. The WebSocket suite exercises automatic delivery and reconnects.

```sh
cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa
cargo test --locked --manifest-path crates/Cargo.toml --workspace --features urbudget-core/test-support --no-fail-fast
node web/scripts/sync-v2-checks.mjs --structural
node web/scripts/sync-v2-checks.mjs --structural --live-off
node web/scripts/sync-v2-checks.mjs --structural --snapshot-live
node web/scripts/sync-v2-checks.mjs --structural --compat
node web/scripts/sync-v2-instances.mjs --live
node web/scripts/sync-v2-protocol.mjs
```

These commands type-check the core and tests for both desktop targets without linking the bundled SQLite library.

```sh
for target in x86_64-unknown-linux-gnu x86_64-pc-windows-msvc; do
  LIBSQLITE3_SYS_USE_PKG_CONFIG=1 cargo check --offline --locked --manifest-path crates/Cargo.toml -p urbudget-core --tests --target "$target"
done
```

The [desktop CI matrix](../../../../.github/workflows/sync-v2.yml) includes all four structural runs on macOS, Linux and Windows. To isolate one case use `--structural --only restore-move-true`. See [local diagnostics](../../../../web/SYNC_V2.md#diagnosing-a-local-budget) for queued saves, outcomes and blocked Undo operations.

## Compatibility and release

Save format 4 changes the meaning of new structural edits. Accepted saves in formats 1 through 3 retain their original replay behavior. The SQLite writer fence advances to 11. Recovery format 3 carries the original operation sequence. A version 2 draft contains no evidence that a balance was a relative move. Historical checkpoints without writer IDs cannot identify an identical overwrite. Existing incorrect balances cannot be reconstructed unambiguously from a snapshot.

Production flags and deployed services were untouched. Verify the native Windows and Linux jobs, real device background behavior and a hosted mixed-version upgrade before rollout. Distribute compatible readers first. A client that cannot interpret a new action must keep pending local work and stop on the unsupported version.
