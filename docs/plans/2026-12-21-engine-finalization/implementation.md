# One sync writer and automatic legacy conversion

This implements the [revised review](architecture-review.md) and continues the
[earlier engine work](post-review/remediation.md). Production was left unchanged.
The last read-only inventory showed seven active and two trashed legacy **objects**
in v2 accounts. An old encrypted object does not imply an active v1 client.

The [follow-up cleanup](cleanup.md) covers idle sync, report publication,
automatic cancellation, upload ownership and the latest client checks.

## Six changes

1. **Separate historical tests from current behavior.** The [retired merger](../../../crates/urbudget-core/tests/historical/)
   and [old HTTP handler](../../../web/test/legacy-worker.ts) are test fixtures.
   The production entry point rejects v1 sync requests. The loopback runner
   starts that entry point by default and checks HTTP 426. Runs that seed v1
   data explicitly use the historical handler.
2. **Choose one way to publish.** [Rust](../../../crates/urbudget-services/src/cloud/v2/publish.rs)
   uses format 10 for all new content. The [Worker](../../../web/src/sync-v2/repository.ts)
   checks the parent twice. It refuses new old-format uploads at cutover and
   honors receipts and requests already prepared. A disabled enrollment switch
   queues new work locally and leaves converted streams writable. Trash and
   purge require only a capability marker. An explicit reset of an unmigrated
   account uses one conditional v2 control.
3. **Keep writes precise.** [The store](../../../crates/urbudget-core/src/store.rs)
   and [writer](../../../crates/urbudget-core/src/ordered_edits/actions/writer.rs)
   share typed targets for a single memo, payee text or status change. Eligible
   writes verify one complete posting, including an explicit equal decision.
   Relationships and money movements use the grouped executor so their guards
   and inverses stay together. [Current tests](../../../crates/urbudget-core/tests/atomic_operations.rs)
   replay the actual published effects and compare both rows and ownership.
4. **Limit preparation and recovery work.** Read the queued prefix from the
   journal. Borrow the saved projection to verify a complete prefix and recheck
   the revision and SQLite data version inside the transaction. An existing
   journal avoids a separate owned copy of the saved file. Rotation, conversion,
   restore and large updates produce checkpoints. Small deltas avoid compressing
   the whole budget when its recovery size is provably safe. A new chain has at
   most 31 deltas of at most 256 KiB each. Verification still visits the budget.
5. **Bind calculations to their inputs.** [Funding history](../../../crates/urbudget-core/src/funding.rs)
   holds one immutable budget, calculation context and occurrence set. A caller
   cannot supply another budget to the reservation step. A month-only request
   uses no system day. Summary reuse checks the revision, month and date and
   falls back to fresh calculation when they change.
6. **Enforce one host contract and rehearse cutover.** Desktop, iOS and Android
   consume the same [versioned edit results](../../../shared/fixtures/edit-results.json).
   On a stale or unsupported patch, reload committed state without resubmitting.
   Tests cover retries beyond 64 local request receipts, an intervening equal
   write across the 100-entry history window, and a 512-edit page boundary.
   The [CI matrix](../../../.github/workflows/sync-v2.yml) also runs encrypted
   conversion with an interrupted receipt, cold join and retained trash.

## Conversion and recovery

At release follow the [deployment order](../../../web/SYNC_V2.md#deployment-boundary).
Apply 0022 through 0025 in order before deploying this Worker. Qualify compatible
readers and rollback builds before enabling `SYNC_EFFECTS_ENABLED="1"`. Leave
real-time notifications independent. A current client talking to a server
without effects support will keep edits queued for an unconverted budget.
An older client that cannot read format 10 will need an app update.

[Conversion](../../../crates/urbudget-services/src/cloud/v2/conversion.rs) runs
after ordinary sync on an unlocked, entitled client. It needs no open budget,
review or financial decision. It verifies the encrypted source, compares a
reopened checkpoint with the entire original JSON and uses the existing
durable delivery slot. The original key, budget identity and history stay
intact. A lost reply reuses the request. A competing change invalidates the
old parent. Trash stays in trash with its original deadline. The migration
adds no user transaction or artificial edit receipt.

The [backup policy](../../../web/migrations/0025_legacy_conversion.sql) keeps the
original encrypted object for up to 14 days, capped at the original retention
deadline for trash. Purge, replacement of the incarnation, account removal
and key reset release the reference earlier. This is a recovery window for an
operator with an authorized client. No second budget appears in the app.

Monitor only aggregate state after release. The second query requires 0025.

```sql
SELECT state, count(*) AS remaining
FROM sync_heads_v2
WHERE json_extract(payload,'$.format') = 'legacy-v1'
GROUP BY state;

SELECT count(*) AS retained_originals
FROM sync_conversion_backups
WHERE expires_at > strftime('%Y-%m-%dT%H:%M:%fZ','now');
```

A pending count can reflect an offline or locked device, entitlement, a pause,
or a failed conversion. Check the last receipt code and retry state before
investigating the object. If necessary, pause publication and keep readers,
receipts, schema and object references intact. Never replay old ciphertext over
a newer version. Retain older decoders until offline queues, files and backups
can be upgraded safely.

## Reproduce locally

```sh
cargo test --locked --manifest-path crates/Cargo.toml --workspace --features urbudget-core/test-support --lib --tests
cargo test --locked --manifest-path crates/Cargo.toml -p urbudget-core --release --test atomic_operations -- --include-ignored --test-threads=1
cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa
(cd web && npm run check)
node web/scripts/sync-v2-checks.mjs --only PAUSE,WIRE,FACTS-REBASE
node web/scripts/sync-v2-checks.mjs --only LEGACY-NINE
node web/scripts/sync-v2-instances.mjs --legacy
node web/scripts/sync-v2-instances.mjs --live
node web/scripts/sync-v2-approval.mjs
node web/scripts/sync-v2-protocol.mjs
```

All migration scenarios used disposable local accounts. The nine-object run
interrupted the first committed response, restarted and unlocked the client,
verified nine distinct conversions and checked all seven active amounts and
both trash deadlines. Another device made no further conversions. Worker
tests independently cover racing conversion, replay, pause, purge and expiry.

## Measured cost

Median of three optimized Apple Silicon samples for one memo change to a
two-split transaction. The baseline is the [original measurement](architecture-review.md#2-the-highest-value-performance-finding).
The timings exclude encryption, network, UI and setup.

| 50,000 transactions | Before | After |
| --- | ---: | ---: |
| Local save without a binding | 163.7 ms | 25.1 ms |
| Local save with a binding | 213.2 ms | 51.3 ms |
| Separate resolution and verification | 58.6 ms | 56.4 ms |
| Raw effects JSON | 201 bytes | 201 bytes |

The linked save was about 76% faster in this workload. Full verification is
still proportional to budget size. These results cannot predict phone latency
or the time to sync a large account.

## Validation results

These are separate runs with overlapping coverage. Counts include compatibility
tests. Historical merger tests do not establish behavior of today's writer.

| Run | Outcome |
| --- | --- |
| Rust workspace on macOS | 2,143 passed, 8 optional benchmarks ignored |
| Optimized atomic operations | 39 passed, including all four benchmarks skipped by this suite in debug |
| Historical scenarios included above | 59 merger fixture tests, 26 in the two renamed integration suites and 33 in the historical field suite |
| Worker | TypeScript check passed, 473 tests passed |
| Desktop | TypeScript check passed, 1,792 tests passed, one opt-in typing benchmark skipped |
| macOS native shell | 5 passed |
| iPhone and iPad simulators | Each executed 693 with zero failures and two opt-in performance tests skipped |
| Android | 880 unit tests passed and the native sync test passed on an emulator |
| Linux ARM64 | 1,430 core and integration tests passed, 6 optional benchmarks ignored |
| Windows MSVC and Linux x86-64 | Cross-target type checks of the core and its tests passed |

The independent-client suites passed 16 atomic, 14 ordered, 29 action,
25 structural and 21 execution cases. The original 27 decision scenarios
passed in four configurations. The 28-case suite with the new history boundary
passed with live notifications and the old actions flag enabled together and disabled together. Live delivery passed 15 scenarios. The two protocol-1 return and
reset cases and ten approval and recovery scenarios passed. The local
protocol test also covered the historical three-object migration and an
upload interrupted after object storage.

No signed release, production payload, native Windows runtime or physical
phone was exercised. Qualify a signed upgrade with pending work, rollback,
background and low-memory behavior before deployment. The migration will
only be complete once the outstanding legacy objects are converted or reach
their normal retention deadline.
