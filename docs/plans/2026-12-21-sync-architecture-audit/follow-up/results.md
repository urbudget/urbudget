# Sync verification results

> This is the original review, before the fixes. See the [implementation and recheck](implementation.md) for current results.

21 December 2026 · [Review and failure analysis](README.md) · [Review runner](run.mjs) · [Cases](../../../../web/scripts/sync-v2-structural.mjs)

These results cover the local working tree at review time. They do not measure the incidence of a bug in production. The new probes deliberately put two devices offline and control the order in which they reconnect.

## Shared engine matrix

Three independent macOS processes per case ran the native Rust service against their own SQLite files and the same local Worker using D1 and R2. The runner verified both advertised flags at bootstrap. “On” and “off” refer to live notifications. The probes explicitly requested sync in a controlled sequence. The separate WebSocket suite below exercised automatic delivery.

| Scenario | Actions, live on | Actions, live off | Snapshots, live on | Snapshots, live off |
| --- | --- | --- | --- | --- |
| `automatic-occurrence` | FAIL | FAIL | FAIL | FAIL |
| `duplicate-bank` | FAIL | FAIL | FAIL | FAIL |
| `duplicate-occurrence` | FAIL | FAIL | FAIL | FAIL |
| `mixed-control` | PASS | PASS | PASS | PASS |
| `raw-purchase` | FAIL | FAIL | FAIL | FAIL |
| `restore-move-false` | PASS | PASS | PASS | PASS |
| `restore-move-true` | FAIL | FAIL | FAIL | FAIL |
| `restore-save` | FAIL | FAIL | FAIL | FAIL |
| `split-clear-false` | FAIL | FAIL | FAIL | FAIL |
| `split-clear-true` | PASS | PASS | PASS | PASS |
| `stale-schedule` | FAIL | FAIL | FAIL | FAIL |
| `target-merge-false` | PASS | PASS | PASS | PASS |
| `target-merge-true` | FAIL | FAIL | FAIL | FAIL |
| `transfer-shape-false` | FAIL | FAIL | FAIL | FAIL |
| `transfer-shape-true` | FAIL | FAIL | FAIL | FAIL |
| `two-merges` | FAIL | FAIL | FAIL | FAIL |
| `two-sources` | FAIL | FAIL | FAIL | FAIL |
| `undo-control` | PASS | PASS | PASS | PASS |

All 18 cases ran in every configuration. Each column has five passing controls and 13 failed assertions. The failures describe six distinct behaviors. A passing control checks a closely related sequence, such as a different upload order or the same commands without recovery.

## Reproduce locally

Use the project's normal Rust and web development dependencies, including a Node version with `node:sqlite`. Run the commands individually from the repository root. Each failing run returns a nonzero exit code. Run sequentially so only one local Worker is active.

```sh
cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa
probes=docs/plans/2026-12-21-sync-architecture-audit/follow-up/run.mjs
node "$probes"
node "$probes" --live-off
node "$probes" --snapshot-live
node "$probes" --compat
```

For one case, run `node "$probes" --only duplicate-occurrence`. The runner now invokes the permanent structural suite with the existing atomic test fixtures. It uses the local Worker on loopback. Recovery tests inject a commit failure only in the disposable test database and verify the restored draft before syncing.

## Existing checks rerun

| Scope | Outcome |
| --- | --- |
| Rust core | 90 passed across sync changes, ordered storage, live sync merge, ordered edits and atomic operations |
| Rust transport | 2 passed. Dependency graphs for macOS, Windows, Linux, iOS and Android had no dependency on the core or services crates |
| WebSocket and native clients | 15 passed, including automatic wake, missed notifications, reconnect and response loss |
| Atomic integration suite | 16 passed with action pages and 16 passed in compatibility mode |
| Desktop UI | 77 passed across cloud live, invalidation, schedule modal and budget hook tests |
| Android | 35 debug unit tests passed for sync invalidation, approval, category and schedule writes, and menu labels |
| Apple | 23 passed on an iPhone simulator and 23 on an iPad simulator for invalidation, standing and keys |

The following checks exercise the shared service and Worker separately from the new scenarios.

```sh
cargo test --locked --manifest-path crates/Cargo.toml -p urbudget-core --features test-support --no-fail-fast --test sync_changes --test ordered_storage --test historical_live_sync_merge --test ordered_edits --test atomic_operations
cargo test --locked --manifest-path crates/Cargo.toml -p urbudget-sync-transport
node web/scripts/sync-v2-instances.mjs --live
node web/scripts/sync-v2-checks.mjs --atomic
node web/scripts/sync-v2-checks.mjs --atomic --compat
```

## Platform limits

[Desktop](../../../../desktop/src/cloud.ts#L241), [Android](../../../../android/app/src/main/java/app/urbudget/nativeapp/MainActivity.kt#L122) and [Apple](../../../../ios/UrBudget/Core/SyncCoordinator.swift#L125) use the [shared live service](../../../../crates/urbudget-services/src/cloud/live.rs#L302). The new failures were reproduced through that shared native stack on macOS. The platform tests cover their respective adapters. The complete matrix was not repeated on individual phones or other desktop operating systems.

This pass did not exercise native Windows or Linux builds, physical-device suspension, mixed released versions or hosted staging. The [checked-in settings](../../../../web/wrangler.jsonc#L55) and [action page gate](../../../../web/src/sync-v2/index.ts#L72) were inspected locally. Deployed flags were neither queried nor changed.
