# Automatic sync implementation and verification

21 December 2026 · [Design and release gates](2026-12-20-automatic-sync-architecture.md) · [Delivery protocol](../../web/SYNC_V2.md)

**Development implementation. Production rollout remains off.** All clients use the shared Rust decisions. A device can start with a full encrypted checkpoint, apply its outstanding changes against a verified base and publish conditionally. The server orders accepted writes. Wall clocks, notifications and the order in which a client opens screens do not choose winners.

## What changed

1. **Characterization.** [Core scenarios](../../crates/urbudget-core/tests/sync_changes.rs) and [three-client tests](../../web/scripts/sync-v2-checks.mjs) check amounts, allocation identities, balances, manual decisions, duplicate markers and continued syncing after a collision. The [instance runner](../../web/scripts/sync-v2-instances.mjs) also has a repeatable performance comparison.
2. **Readers and storage.** [Format checks](../../crates/urbudget-core/src/format.rs) keep budget schemas 2, 3 and 4 on SQLite protocols 3, 4 and 5 respectively. An upgraded checkpoint requires envelope 4 on both cloud protocols. The standard schema for new budgets stays at 3. The first edit requiring new evidence takes a verified backup and raises the floor atomically with the save. Undo can remove the facts but cannot lower the floor. A previous reader preserves its pending work until it can read the new format.
3. **Posting evidence.** [Posting facts](../../crates/urbudget-core/src/posting_facts.rs) preserve the cause of a status per source account, transfer destination or identified split. A manual clear survives loss of a bank match. A clear supported only by the lost match goes away. A deliberate un-clear can have the same display as the default. A second identical action leaves redo intact. Bank claims carry signed amount, date, tolerance and identity. A losing match releases its own identifiers and inferred metadata. A generated duplicate can be discarded only with positive evidence that it is still the untouched generated copy. [Alerts](../../crates/urbudget-core/src/sms_import.rs) supply duplicate markers without proving settlement.
4. **Merge.** [Change descriptions](../../crates/urbudget-core/src/sync_changes.rs) address records, nested fields, keyed collections and removals. [The merger](../../crates/urbudget-core/src/sync_merge/edits.rs) separates account moves, monetary distributions, status and valid reconciliation proofs. Independent changes accumulate. For competing valid writes to one field, the last successfully published change wins. Separately entered purchases and adjustments stay separate. Ambiguous legacy split identities and inseparable financial operations keep a coherent allocation. Matching never relies on date and amount alone. Legacy history cannot reveal an unrecorded reason for clearing.
5. **Recovery and retries.** [Both delivery paths](../../crates/urbudget-services/src/cloud/sync.rs) call the same recovery check before advancing a merge. Displaced information has a reason and identity. The [store](../../crates/urbudget-core/src/store.rs) verifies the local backup and reuses an identical copy on retry. Competing server work gets a readable recovery copy. Stale parents trigger recomputation against the new head. An existing prepared publication keeps its identity. Its acknowledgement covers only its captured revision. A failed write or failed backup leaves work pending.
6. **Writers and hosts.** [Writer registration](../../crates/urbudget-core/src/commands.rs) covers editors, scheduled work, imports, loans and reconciliation. Successful command fixtures exercise forward and inverse patches. Month and category identify assignments. Split order remains significant. The single-row shortcut commits the same evidence as a bulk edit. Whole saves, raw patches, adoption and history keep separate entry points so a restore can restore prior evidence. Desktop, Apple and Android treat an old ordinary conflict as pending. The assistant guide reflects this. Sign-in, device authorization, intentional deletion safeguards and local edits to reconciled history keep their separate protections.

## Release controls

The reader is independent of fresh writer adoption. Debug builds exercise adoption. Release builds require the build-time setting `URBUDGET_WRITE_POSTING_FACTS=1` to start new adoptions. Once upgraded, a budget always retains the new behavior. Use disposable data for testing against old builds. Production live delivery, fast saves and new-format adoption were not enabled.

Run ordinary sync first on a pinned candidate with the supported release binaries. Verify old-first and new-first edits, offline upgrade, recovery and restore, then mixed desktop and physical mobile devices including background suspension. Measure memory on constrained devices. Use the [rollout and rollback procedure](2026-12-20-automatic-sync-architecture.md#release-and-rollback) for staged delivery. Stop new adoptions on a financial regression. Preserve the readers, encrypted objects, receipts, pending writes and recovery files.

## Performance sample

The same synthetic transaction received two competing memo edits. The table measures the final publisher on this Mac in debug builds. Time includes the local Worker round trip for the merge and publication. Memory is sampled resident memory of the merging process across the scenario. Each row produced one encrypted upload, one accepted commit and one additional backup on that publisher. Further catch-up passes produced no additional publication.

| Native client | Rows | Save | Merge and publish | Peak sampled RSS | Encrypted upload |
| --- | ---: | ---: | ---: | ---: | ---: |
| Earlier development build | 1 | 1 ms | 115 ms | 97,408 KiB | 410 B |
| Updated development build | 1 | 3 ms | 262 ms | 98,400 KiB | 411 B |
| Earlier development build | 50,000 | 580 ms | 5,317 ms | 690,544 KiB | 400,753 B |
| Updated development build | 50,000 | 628 ms | 5,767 ms | 700,064 KiB | 400,755 B |

One run per build under concurrent compilation cannot isolate a performance regression. These numbers are a starting point for repeat measurements on release hardware. The large fixture exceeded 680 MiB in the new debug client. Run from `web` with `node scripts/sync-v2-instances.mjs --profile --large-transactions 50000`. Set `SYNC_QA_BASELINE` to a previously built native client to repeat with that executable. The profile requires a managed local Worker.

## Local verification record

Tests ran on macOS in a working tree with concurrent account and editor changes. Treat this as development evidence. The runs span several builds as issues were corrected.

| Area | Results |
| --- | --- |
| Shared engine and native bridges | 2,061 passed, five opt-in timing tests ignored. Includes 33 focused field and evidence regressions. A zero-deadline loopback sign-in test timed out once under load. A complete rerun with four test threads passed. |
| Worker | Type-check and 466 tests passed, plus the local D1/R2 protocol verification and 10 approval, pairing and key scenarios. |
| Native clients | All 38 audit runs passed across the two publication orders. The five evidence checks passed with normal delivery and with live disabled. Twelve additional compatibility, import, recovery and finance checks passed. Older clients here were cached development executables. |
| Delivery | 45 checks passed across live, disabled, observation-only, preflight, batching and legacy operation. Another 35-scenario run included 900 deterministic edits and a 50,000-transaction encrypted checkpoint. These groups overlap. |
| Desktop | TypeScript, production frontend build and six Tauri tests passed. The full UI rerun passed 1,814 tests with one skip. The account-picker keyboard test selected a different account once in a previous run. |
| iOS and iPadOS | 62 focused cases per simulator, including status, search, import, register edits, patch and undo. All test files compiled in the final runs. |
| Android | The debug app built. The 30 sync JVM tests and the emulator lifecycle test passed with isolated test source sets. The instrumentation exercised a queued SMS import, lock, unlock and delivery to the local Worker. No changes to unrelated test files were used to obtain these passes. |

**Android release blocker.** The complete unit and instrumented test targets failed to compile during a concurrent editor API change. For example, `BudgetPatchTest.kt` and `EngineEditEquivalenceTest.kt` still called `upsertRecord`. Earlier complete unit runs also had failures in the investment, balance-sheet and page-loading tests. Rerun the full targets once those call sites and expectations are updated. The isolated checks used the repository's three sync unit test classes and `EnglishWords.kt`, plus the existing `SyncV2RuntimeTest.kt` and `SmsInboxTest.kt` for instrumentation.

**Remaining release evidence.** Windows and Linux weren't executed locally. Physical phones, tablets, a desktop paired with a physical phone, supported store binaries and a complete run on one pinned revision are still required. No production account, flag, remote deployment or real financial data was used for the synthetic tests.

## Reproduction

From the repository root, with dependencies and the native toolchains installed, run the following against synthetic local budgets.

```sh
cargo test --locked --manifest-path crates/Cargo.toml --workspace --no-fail-fast
cargo test --locked --manifest-path desktop/src-tauri/Cargo.toml --lib
cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa
(cd desktop && node_modules/.bin/tsc -b && npm run test:ui)
cd web
npm run check
node scripts/sync-v2-protocol.mjs
node scripts/sync-v2-approval.mjs
node scripts/sync-v2-checks.mjs --only FIELD-MERGE,FACTS,FACTS-V1,FACTS-REBASE
node scripts/sync-v2-checks.mjs --only FIELD-MERGE,FACTS,FACTS-V1,FACTS-REBASE --live-off
node scripts/sync-v2-checks.mjs --only FACTS-UPGRADE --old "$PRE_FACTS_CLIENT"
node scripts/sync-v2-checks.mjs --only FIELD-UPGRADE --old "$PRE_FIELD_CLIENT"
node scripts/sync-v2-instances.mjs --rounds 300 --large-transactions 50000
```

The [CI workflow](../../.github/workflows/sync-v2.yml) also exercises live, polling, observation-only, preflight, fast and slow batching, legacy and platform jobs. The two compatibility checks above require the corresponding earlier executables.
