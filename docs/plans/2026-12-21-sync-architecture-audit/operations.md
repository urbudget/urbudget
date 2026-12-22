# Sync operations and ownership

21 December 2026 · [Previous implementation](implementation.md) · [Current protocol](../../../web/SYNC_V2.md)

## What changed

1. **One save, ordered operations, one receipt.** A local failure rolls the save back. A valid save can contain multiple commands, each with its own dependencies. When a concurrent change invalidates an assignment, the separate memo still applies. A money move keeps both legs together. The local database and Undo stack use a single save boundary. A network page carries up to 512 complete saves.
2. **Commands record edits before coalescing.** The shared [command writer](../../../crates/urbudget-core/src/commands.rs) resolves each step, records assignments and signed moves in command order, and supplies the affected row writes and before-images to the [field writer](../../../crates/urbudget-core/src/ordered_edits/actions/writer.rs). The status shortcut verifies its single row. Imports, loan actions, schedules and other writers that generate rows still collect changed rows at command completion. The combined SQLite and UI patch never supplies the operation order. Whole-budget replacements and old files have only a before and after image.
3. **One execution result per operation.** The [engine](../../../crates/urbudget-core/src/ordered_edits/actions.rs) records accepted field writes even if the receiving device already has the same bytes. Rejected writes acquire no ownership. The execution result updates encrypted writer history and the local trace. Evidence attached to a bank match is itself a write. A later identical clear or memo blocks an earlier device’s published Undo. Guards run once for the entire inverse.
4. **Transport stays independent.** The [wire client](../../../crates/urbudget-sync-transport/src/lib.rs) sends encrypted pages and verifies installation receipts. A [service adapter](../../../crates/urbudget-services/src/cloud/v2/read.rs) handles the verified suffix using the shared engine. The [CI job](../../../.github/workflows/sync-v2.yml) compiles the wire client separately and checks its dependency tree. Delivery needs no budget types or financial rules.
5. **Replay and failure tests.** The [SQLite tests](../../../crates/urbudget-core/tests/atomic_operations.rs) include 32 deterministic histories with both server orders, different save boundaries, repeated writes, every page cut, duplicate IDs, bad receipt ordinals, restarts and serialized writer state. The expected values and owners come from the submitted commands. The [three-client tests](../../../web/scripts/sync-v2-atomic.mjs) check the two original failures with live notifications on, off and in compatibility mode.

## How to investigate a save

Run the [read-only inspector](../../../web/scripts/sync-v2-state.mjs) against a consistent local test copy. Find the save ID and its server version and ordinal. The outcome reports the operation count, distinct written targets, blockers and whether the original save is recoverable. The local trace lists operations in array order. The inspector excludes financial values and paths. A partially applied save has an accepted receipt and a local copy of the original input. Sync continues automatically.

## Compatibility

The current writer uses envelope 9, save version 3 and SQLite writer capability 10. Versions 1 and 2 of a save replay under the earlier rules, including their historical ownership behavior. Compatibility snapshots made by this client also preserve encrypted writer IDs. An older snapshot with no IDs cannot reconstruct an invisible overwrite of an identical value. A client that cannot interpret the new envelope must update before continuing on that stream.

No deployment or production flag change is part of this work. The test matrix below uses a disposable local Worker and synthetic data. Windows and Linux still need native CI, and mixed released builds and hosted staging need verification before production rollout.

## Local verification

| Area | Result |
| --- | --- |
| Shared code | 1,306 core tests passed and two ignored. 358 service tests passed. 90 focused sync tests and 74 other integration tests passed. |
| Transport and bridges | Two standalone transport tests, ten Android bridge tests and three iOS bridge tests passed. The dependency check passed on macOS and for both Windows and Linux target graphs. |
| Worker and delivery | 469 web tests passed. All 16 atomic cases passed in each of three delivery modes. Both notification settings passed 29 action and 14 ordering cases each. Four migration cases passed. |
| Recovery and live delivery | 15 WebSocket, 10 preflight, two notification-off and 35 lifecycle cases passed. The protocol harness passed. Batched and separate bank claims produced the same budget and writer map. |
| Desktop | TypeScript build, six macOS host tests and 1,774 UI tests passed. One UI test skipped. |
| Android | 877 JVM tests passed. Both debug native libraries built. The local Worker instrumentation test passed on a new API 37 emulator, including background retry and cloud-only restore. |
| Apple | iPhone and iPad simulators each ran 703 tests with two skips and zero failures. Two additional, freshly created simulators used an ad hoc signed debug app. The iPhone uploaded a new synthetic budget and the iPad discovered the same budget. Both reported synced with no pending changes. |

The same-value Undo and mixed-save tests failed on the original code. The compatibility test caught missing writer IDs in snapshot delivery. The separate bank-match test caught an evidence-only posting dropped during grouping. Both cases passed after correction. A sign-in test with a zero-duration deadline failed intermittently in parallel. The test now waits for the listener to report readiness before exercising that deadline. The production handler is unchanged. The full parallel suite and eight additional runs of all nine callback tests passed. Unsigned Apple builds could run the test suites but could not save sign-in credentials. The cross-device smoke test used local simulator signing.
