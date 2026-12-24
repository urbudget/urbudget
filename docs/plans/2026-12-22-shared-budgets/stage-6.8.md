# Stage 6.8 · Encrypted publication on disposable devices

Local qualification on 23 December 2026. **File conversion stays disabled.** The apps still create storage 5 files, use the ordinary publisher and retain their existing protocol. The trial runs in a separate service executable. It deliberately pays for a complete comparison on every eligible upload. These results establish correctness for the covered cases. They do not establish a production memory or latency improvement.

## Scope and invariants

* The [QA service](../../../crates/urbudget-services/src/cloud/v2/history_qa.rs) uses the actual bootstrap, protected key material, grant verification, encrypted publication, installation and receipt paths against a loopback Worker. A shared edit needs a writable role, matching identity, versions, keys, roster, epoch, personal record and authenticated content. A pending key rotation or paused publication stops it.
* Only the separately built example registers an empty disposable device under the integration runner. It checks the loopback origin. The [core gate](../../../crates/urbudget-core/src/sync_storage/history_qa.rs) restricts writer registration to this device. Only an exclusively created download can start a history on its first clean, verified receive. The older file on another device stays unchanged. A partial first download leaves the ordinary format or a fully committed history. An earlier binary must refuse a trial file.
* A private memo, eligible payee or manual clearing edit, or a shared memo can supply the actual outgoing page. The complete publisher independently determines eligibility for a checkpoint and provides the reference result. The service checks the action, page, decrypted payload and proof. The frozen journal must reproduce the complete ledger and writer and Undo records. Shared checks cover the recipient and the owner's private fields. Mismatches stop the send. Unsupported actions and checkpoints use complete publication.
* The budget transaction pins the execution and immutable request together. The catalog reserves the sequence against that evidence, using catalog-before-store locking. Reopening after either transaction resumes the same operation. Before sending, look up an existing receipt, then recheck the live head and authority. A newer head cancels the stale sequence while preserving pending edits for reconciliation. A cancellation can have a null accepted version. Only acceptance advances the confirmed projection. Terminal cleanup resumes after a crash, without opening every clean budget for writing.
* No transaction or store lock spans HTTP. Local changes made after preparation stay queued. If access is lost, existing recovery preserves unsent work for its author and requires an unlock to restore it.

## Reproduction

Use two independent Cargo output directories. The ordinary service and the trial share the example name. Keep the ordinary executable for earlier-client and platform checks. Use a separately saved 6.7E executable for PREVIOUS.

```sh
cargo build --locked --offline --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa --features keyring
CARGO_TARGET_DIR="$PWD/crates/target/history-qa" cargo build --locked --offline --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa --features keyring,history-qa
SYNC_QA_LOCAL_BINARY="$PWD/crates/target/debug/examples/sync_qa" \
SYNC_QA_HISTORY="$PWD/crates/target/history-qa/debug/examples/sync_qa" \
SYNC_QA_PREVIOUS="$PREVIOUS" SYNC_QA_ONLY="history " \
node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture
```

The [service scenarios](../../../web/scripts/sync-v2-history.mjs) use generated data. Each restart test exits the service process at 13 distinct points, from the uncommitted pair through sequence advance and cleanup. For both private and shared files require exactly one accepted commit, matching state on a peer and no abandoned records after restart. The checkpoint test checks every step through the first compaction and the next incremental edit.

## Local evidence before integrating the parallel rollout branch

* Ten service scenarios passed with the 6.7E peer, including 26 injected exits, a lost reply with a newer local save, two competing-head races, locked removal, post-acceptance demotion, a checkpoint and an existing-file upgrade. All four service cases also passed against 6.6. The authenticated owner and editor case passed at 50,000 transactions against 6.7E. The standalone compatibility rehearsal passed against seven earlier local builds from 6.4 through 6.7E. Only the unit-test bridge exercises conversion on disposable copies.
* The macOS Rust workspace passed 2,297 tests with 16 ignored. Tauri passed 12 with three ignored. A network-disabled Linux image passed 1,820 with ten ignored, including the history feature. Desktop passed 1,824 with one skipped and web passed 547. Each iOS simulator ran 724 with three skipped and also passed a local household exchange. Android passed 915 JVM tests and the ARM64 emulator sync test. Windows MSVC core, Linux x86-64 core, ARM iOS and x86-64 Android were compile checks.
* The ordinary clients passed 133 structural, action, ordered, execution, decision and atomic checks and eight tagged-client cases. Worker tests passed 89 sharing cases across the delivery modes, 26 baseline and preflight cases, both 50 MiB boundary uploads and the local migration rehearsal. The two 50,000-row mixed workloads passed.
* The first Linux run exposed a missing distinction between a registered service device and a core fixture. The corrected gate passed the full rerun. A concurrent example build also replaced the executable during three action checks. All 29 passed with the ordinary executable restored and separate build directories.

## Integrated review

The [post-implementation review](stage-6.8-review.md) records the rollout integration,
changes to the ordinary sync path and tests repeated on the combined code.

## Release decision

Keep existing files on the ordinary writer. Before rollout, measure the new path without the complete reference in a controlled build, prove bounded warm work and compare fallbacks on real workloads. Test stale permission changes, late receipts, locked-device recovery and suspension across more devices. Conversion needs its own coordinated library lock, recoverable backup, restore rehearsal, explicit shared-file and downgrade policies, and native Windows and physical-device qualification. Program exits exercise transaction recovery. Power loss and full-disk failure remain separate tests.
