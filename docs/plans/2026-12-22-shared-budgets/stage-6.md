# Stage 6 · Local rollout qualification

**Decision on 22 December 2026 — keep external sharing closed.** The biggest local register missed both foreground timing goals. An independent review, a decision about storage and recovery, and release hardware and hosted qualification are still required. All accounts, keys, test data and network endpoints used here were local fixtures. No production settings, migrations, devices or accounts were changed.

## Upgrade and rollback

1. Keep [one authoritative writer](architecture.md) and the same budget identity, edit order and receipts. Inventory installed app versions, private and shared heads, retained trash, proofs, outstanding requests, keys and referenced objects before a cutover. Compare protected snapshots and reconcile pending deliveries before permitting a new writer.
2. Rehearse [the ordered migrations](../../../web/SYNC_V2.md#deployment-boundary) through 0029. The populated 0026 test has seven active and two trashed budgets. It compares heads, identities, retained history, edit positions and foreign keys. Migration 0028 retires unaddressed preview invitations. Migration 0029 adds an inbox index and preserves addressed invitations. An experimental 0027 with a different schema needs separate inspection.
3. Ship compatible readers on every supported store before enabling conversion. The December release at `6353eee2` needs an update **on the first converted private budget**, even before sharing. The later `58125b25` build understands private effects but needs an update on promotion. A device may have unsent work. Preserve its library and journal and upgrade in place using the same account and sync key. Keep unrelated compatible private budgets syncing. A dormant old device cannot see a warning shown only in the new app.
4. In an isolated environment first, enable the [sponsor cohort](../../../web/SYNC_V2.md#local-sharing-and-upgrades) independently from live delivery. Start closed. A small test cohort may issue addressed invitations when admissions are open. Test both paid and unpaid recipients outside the cohort. Require evidence at each increase. Never activate a real account as a side effect of qualification.
5. For sender load, stop fast saves. For listener trouble, disable live hints and verify HTTP recovery. To stop onboarding close admissions and set the sponsoring cohort to zero. To hold shared financial changes also enable `SYNC_SHARED_WRITES_PAUSED`. A new first checkpoint waits while the owner is outside the cohort. Existing readers, key rotation, removal, account safety, private sync and receipt reconciliation must keep working.
6. During a pause, resolve already accepted requests by receipt and keep rejected or uncommitted edits locally. Inspect backlog age, holds and unexpected changes before resuming. Resume ordinary writes first, check convergence and that revoked access stays revoked, then consider other switches individually. Never point old code at promoted heads, delete grants to undo deployment, restore an earlier checkpoint over accepted edits or re-enable a removed member. The narrow pause allows key maintenance and lifecycle operations. For a suspected confidentiality incident, isolate the affected operation and require independent review before resuming.

## Performance on the local host

The [process harness](../../../web/scripts/sync-v2-sharing.mjs) ran separate Rust services against local workerd with D1, R2 and live rooms. First-party Rust packages used optimization level 3 with debug assertions for the loopback API. Dependencies were development builds. Fast saves were on. Each cell uses 20 timed edits, five adds and fifteen status changes. One account uses two devices and a private budget. Two accounts use an owner and editor. Eight add six viewers. All readers had already downloaded the budget. A native token check observed changes without invoking sync. Every timed transaction was checked on every reader at the end.

Times are median / nearest-rank p95 in milliseconds. Commit time means the proxy finished reading the successful commit response. A notification can precede that timestamp. The last reader time measures a database change, sampled about every 20 ms. The last two columns count p95 host wakes and proxied HTTP requests through the settling interval.

| Accounts | Transactions | Local edit | Commit to last reader | Edit start to last reader | Wakes | Requests |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 1,000 | 3 / 10 | 21 / 35 | 531 / 548 | 2 | 8 |
| 1 | 10,000 | 9 / 47 | 73 / 80 | 627 / 655 | 2 | 8 |
| 1 | 50,000 | 30 / 158 | 312 / 326 | 1045 / 1169 | 2 | 8 |
| 2 | 1,000 | 3 / 7 | 32 / 44 | 531 / 556 | 4 | 14 |
| 2 | 10,000 | 6 / 46 | 85 / 92 | 635 / 661 | 4 | 14 |
| 2 | 50,000 | 14 / 142 | 341 / 377 | 1069 / 1251 | 4 | 14 |
| 8 | 1,000 | 2 / 5 | 94 / 135 | 594 / 639 | 10 | 38 |
| 8 | 10,000 | 5 / 32 | 189 / 299 | 736 / 840 | 10 | 38 |
| 8 | 50,000 | 30 / 161 | 707 / 785 | 1462 / 1673 | 10 | 38 |

P95 encrypted uploads stayed between 367 and 369 bytes. One and two accounts each downloaded one content response per edit. Eight accounts downloaded seven. P95 combined HTTP request and response bodies at 50k were 7,272, 11,565 and 31,650 bytes respectively. Counts exclude headers and WebSocket frames. They cannot predict billed D1 operations, R2 costs, battery use or mobile memory. The matrix ran before the final consolidation of the bootstrap query. Some tests shared host resources. The same machine ran every device.

### Visible desktop register

The [rendering check](../../../web/scripts/sync-v2-render.mjs) loads the desktop production bundle in a disposable headless Chromium profile. A pipe connects the bridge to the owner's real Rust process. The app's own listener and timer drive updates. The observer waits for the new payee to be visible in the register, checks the element at the cell's center and waits another animation frame. There is no manual sync, reload, second edit or fallback during a sample. The other readers in the eight-account case use native listeners. These are 20 additions per row, separate from the mixed edits above. The test measures one visible reader and includes serialization across the test bridge. Native WebView timing and physical display latency require installed apps.

| Accounts | Rows | Commit response to visible cell, median / p95 ms | Start of save to visible cell, median / p95 ms |
| ---: | ---: | ---: | ---: |
| 2 | 1,000 | 95 / 102 | 598 / 622 |
| 2 | 10,000 | 229 / 239 | 807 / 834 |
| 2 | 50,000 | 849 / 2,459 | 1,714 / 3,471 |
| 8 | 50,000 | 1,230 / 2,497 | 2,099 / 3,475 |
| 2, separate repeat | 50,000 | 877 / 2,528 | 1,766 / 3,603 |
| 8, separate repeat | 50,000 | 2,446 / 3,860 | 3,397 / 4,739 |

The first set ran alongside other qualification work. The two repeats ran sequentially without concurrent qualification jobs. Both 50k cases still exceeded the [1,000 ms and 2,000 ms p95 targets](stage-4.md#6-build-order-and-release-gates). Investigate native reconciliation, duplicate reads, the cost of serializing and replacing the open budget, and rendering on each installed host. A fast commit or a small upload cannot clear this gate.

With live bytes suppressed **after** the reader connected, its own HTTP repair started 25,255 ms after the commit response. The cell appeared after 25,359 ms. This single 1k trial met the 35-second repair requirement. It does not cover OS suspension, a locked vault, or an editor blocking adoption.

### After sharing in-flight desktop reads

The final bundle made exactly one observed native budget read on each of the 40 large additions. These runs overlapped with local qualification tasks. Use them to identify remaining costs and repeat on release hardware before attributing a speedup to the change. P95 values in each column are calculated independently. Native response includes catch-up, the full open-budget read and transport to the test harness. Display includes the remaining browser bridge, render and frame observation.

| Accounts | Rows | P95 commit to native response | P95 response to visible cell | P95 commit to visible cell | P95 start to visible cell |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 2 | 1,000 | 139 ms | 84 ms | 223 ms | 905 ms |
| 2 | 50,000 | 1,520 ms | 545 ms | 1,920 ms | 3,123 ms |
| 8 | 50,000 | 2,228 ms | 376 ms | 2,551 ms | 4,089 ms |

Even before browser rendering, the large runs exceeded the one-second budget. Profile the native receive path and full database read first. The final silent repeat started HTTP at 25,060 ms and displayed the change at 25,269 ms.

## End-to-end coverage

* The real Worker and independent services passed 18 checks in each of four modes. Live off, shadow delivery, active delivery with normal pacing, and active delivery with fast saves gave 72 passes. The same cases exercise invitation scope, private owner fields, withdrawal, unsent changes, locked recovery, lost keys, ownership transfer and the two older readers.
* A single persistent Worker database survived restarts with mixed live selection, fast saves off, live off, admissions closed, sponsorship at zero and shared writes paused. A lost commit response settled. A separate upload lost its blob response before commit. Its local change stayed dirty while private sync progressed on the other account. Removal and rotation still worked. On resume both queued edits converged and the removed member stayed out.
* A protocol 1 device migrated without duplicate identities. A protocol 1 account could reset its passphrase. HTTP repair ran at 31.2 seconds with live off and 31.1 seconds in shadow mode. The nine-budget case used encrypted fixtures and restarted after an interrupted conversion. The wire test exercised the checkpoint after 32 versions and restore. The field and evidence upgrade tests kept older offline work through an in-place upgrade. The evidence fixture must create the initial budget on the old writer for that editor to have access before conversion.
* Eight targeted wire, upgrade and merge checks passed, including a moving parent and concurrent field edits. Another 20 checks covered drafts, lost receipts, locked retries, rate limits, refusing eviction, trash and derived budgets. One eviction test still matched retired wording. It now checks the current refusal while retaining the restart and state assertions.
* The [Android owner](../../../android/app/src/androidTest/java/app/urbudget/nativeapp/SyncV2RuntimeTest.kt) and a [separate desktop service](../../../web/scripts/sync-v2-mobile-peer.mjs) exchanged an invitation and an edit against one disposable Worker. The service checked that private import IDs did not cross. The owner confirmed the edit and surviving import history, then withdrew access. The peer checked both the listing and the open database. These checks explicitly synchronize between steps. They test interoperability, separately from the automatic timing cases.

## Repeat locally

Use a clean, disposable profile on each client. The scripts require installed dependencies, the local Worker toolchain and synthetic data. Leave `URBUDGET_QA_URL` unset. Point `SYNC_QA_TAGGED` to a locally built `sync_qa` at `6353eee2` and `SYNC_QA_RELEASED` to the distinct build at `58125b25`. Omitting these binaries drops the respective upgrade scenarios. Set `SYNC_QA_CHROMIUM` to a local headless Chromium executable. Run from the repository root.

```sh
cargo build --offline --locked --manifest-path crates/Cargo.toml -p urbudget-services --features keyring --example sync_qa \
  --config 'profile.dev.package.urbudget-core.opt-level=3' \
  --config 'profile.dev.package.urbudget-services.opt-level=3' \
  --config 'profile.dev.package.urbudget-sync-transport.opt-level=3'
npm --prefix desktop run build
npm --prefix web run check
node web/scripts/sync-v2-instances.mjs --legacy
node web/scripts/sync-v2-checks.mjs --old "$SYNC_QA_TAGGED" --only LEGACY-NINE,WIRE,FACTS-UPGRADE,FIELD-UPGRADE
for mode in --live-off --shadow --live --slow-saves --rollback; do
  node web/scripts/sync-v2-instances.mjs --sharing "$mode" --discard-fixture || exit 1
done
for count in 1 2 8; do
  for size in 1000 10000 50000; do
    SYNC_QA_ONLY="timed saves" node web/scripts/sync-v2-instances.mjs --sharing --live \
      --measure-shared --accounts "$count" --sharing-size "$size" --samples 20 --discard-fixture || exit 1
  done
done
node web/scripts/sync-v2-instances.mjs --sharing --rendered --silent --sharing-size 1000 --discard-fixture
node web/scripts/sync-v2-instances.mjs --sharing --rendered --accounts 8 --sharing-size 50000 --samples 20 --enforce-targets --discard-fixture
```

With `--enforce-targets` an out-of-budget p95 fails the run. Without it, inspect `withinTarget` separately from functional success. A negative HTTP offset means the reader started before the proxy finished reading the writer's response. The silent test requires observed dropped traffic, an open channel and a timely HTTP check.

On an isolated Android emulator with the debug and instrumentation APKs built using `-PdebugSuffix=.syncqa`, set `ANDROID_SERIAL` to the disposable emulator and run `node web/scripts/sync-v2-android-ci.mjs --syncqa --household-peer`. On Apple simulators use a debug build for testing, then run `node web/scripts/sync-v2-ios-peer.mjs <simulator-UUID> <UrBudget.xctestrun>`. The Apple exchange needs its own test process because the app opens one library per process. Both peer tests use synthetic identities and an ephemeral loopback endpoint.

## Cross-platform review

The Worker makes the enrollment and write decisions. Desktop, iOS and Android consume the same Rust panel and upload coordinator. All three account screens scope requests to the signed-in address. Cohort removal hides new sponsorship actions while keeping the existing owner’s management actions. Bootstrap uses the existing maintenance query to determine whether a guest outside the cohort can establish a key. During rollback the coordinator looks up or cancels a frozen request before using its delivery slot again. A queued edit stays attached to its original budget and cannot block a private save.

A diagnostic desktop run found two simultaneous full reads on two of five large additions under load. The foreground cloud listener and the other-window check can observe the same commit. They now share a pending read for the same old and new revisions. The result is discarded once the read completes. Access invalidation, an unknown target and a library switch request a fresh snapshot. Both callers still check for editing, unsaved work and a changed open revision before applying. The mobile hosts continue to use the shared native invalidation path.

| Surface | Local evidence | Still needed |
| --- | --- | --- |
| Worker and protocol | 547 Worker tests, 9 protocol and trace checks, migrations, model and local real-process runs | Hosted database, object store and live room behavior, actual cost and failure boundaries |
| Rust workspace on macOS | 2,221 passed, 8 ignored | Signed applications and release performance |
| Desktop UI | Production bundle built, 1,813 passed, 1 skipped, loopback register and timer tests | Large-budget performance and packaged native bridge checks on all desktop hosts |
| macOS desktop host | 12 passed, 3 ignored | Installed keychain, backgrounding, updating, multi-window and release WebView behavior |
| Linux | 1,746 passed, 2 ignored in offline ARM64 Docker, plus x86-64 core cross-check | Installed application, actual credential service and packaged upgrade |
| Windows | x86-64 MSVC core cross-check only | SDK headers, service and host builds, installed credentials, restart and upgrade on Windows |
| Android | 913 unit tests and one emulator lifecycle and peer exchange | Installed upgrades, real hardware, OEM background limits, widgets, battery and memory |
| iPhone and iPad | Each simulator ran 722 tests with 3 skips and zero failures. Each also passed the opt-in household exchange separately. | Physical devices, installed updates with retained credentials, suspension, shortcuts and extensions under account changes |

Both Apple simulators used the ordinary private-budget fixture. The first fixture used the built-in sample, which correctly remained local and had no share action. The exchange verifies the desktop service received the initial iOS name without the SMS IDs, the owner's device saw the new name with its own IDs intact, and removal closed the peer's open budget and removed the listing. The routine suite skips this isolated exchange and two opt-in performance tests. Android and Apple tests exercise real native calls and the host request builders. The full invitation gesture sequence and background delivery across physical devices remain unqualified.

## Release blockers

Keep external sharing closed until the large-register targets are met, signed upgrades and native vaults are exercised, the full-size checkpoint and near-50-MiB upload paths are measured, and hosted rollback, availability and cost are proven in an isolated environment. The local quota and stream rejection tests cannot establish hosted performance. Require independent review of key distribution, recovery, credential replacement and operational controls. A fresh device lacks an earlier trust watermark. The access gate does not encrypt the open SQLite database, its write-ahead log or OS-managed copies. Decide storage, retention and erasure policy before rollout.

Stop on any cross-account disclosure, accepted edit lost or duplicated, revoked write accepted, financial drift, inaccessible authorized reader after rotation, unrecoverable private work, or legacy bypass. Preserve evidence without copying secrets or user data into telemetry.
