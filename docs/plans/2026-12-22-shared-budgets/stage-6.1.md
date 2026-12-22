# Stage 6.1 · Foreground sync performance

**Local result, 22 December 2026.** The desktop register met both foreground p95 goals on the local host. Keep public sharing closed. The measurements below cover the production desktop bundle in Chromium against synthetic accounts on loopback. Installed WebViews, physical mobile devices and hosted infrastructure still need release qualification.

## Where time went

The [Stage 6 runs](stage-6.md#visible-desktop-register) missed the goals even without competing qualification jobs. A short instrumented 50,000-row run found roughly 70 ms per full SQLite read and another 250–290 ms between the native snapshot reply and the visible cell. Every reader reloaded its saved budget before merging. The desktop also read, serialized, transferred and replaced all the rows after the service had already calculated what changed.

* The store reuses the saved light budget only at its current SQLite token. The token includes budget ID, revision and connection data version. A mismatch forces a checked read. Ordered edit projection, receipts, recovery, writer checks, schema floors, personal field filtering and the transactional write still run. The shared view can consume the already owned budget when filtering left it unchanged.
* Diffing an append compares the existing prefix in order and adds the suffix. A move or removal takes the general path. This removes two whole-register indexes for an append. It still walks the prefix.
* One in-memory change can survive a successful receive. It must be a clean transaction-only change with at most 256 upserts and deletions combined, no explicit reordering, adoption or schema change. The store invalidates cached totals, refreshes hidden transaction metadata and strips private import source data from the window reply. The complete saved budget remains the source for exports and future edits.
* A light caller can supply `sinceToken` to `load_budget`. The runtime still closes unreadable budgets first. The store rechecks access, the requested base and the current destination before returning the existing version-1 edit envelope with undo and redo availability. An ordinary load still returns a snapshot.
* Each frontend checks the saved base when queued work actually runs, the destination revision from sync and the envelope before applying it through its existing patch implementation. A different budget, missed revision, stale base, changed access, malformed envelope or reopened file takes the snapshot path. Explicit opens and exports keep their existing behavior. The desktop preserves its editor checks and shares in-flight reads. Mobile totals are calculated against the adopted token.

## Upgrade and rollback

There is no new persisted format, cloud request, key, account capability or migration. Older frontends omit the optional field. Older services ignore it and return a full snapshot. Three additions using this desktop with the prior Stage 6 service all reached the register using exactly that fallback. Restarting loses only the optimization. Reverting the frontend to ordinary loads is sufficient to stop replaying changes.

The [existing rollout order](stage-6.md#upgrade-and-rollback) still applies. Install compatible readers before converting private heads or promoting shared ones. The December release at `6353eee2` needs an update for converted private heads. The later `58125b25` reader handles private effects but needs an update on promotion. Upgrade devices with their library, pending journal, account and key intact. Keep incompatible readers off promoted histories. Use the existing rollout switches for operational rollback and preserve accepted edits, receipts and removals.

## Desktop measurements

Twenty distinct additions per row with fast saves active, using the [Stage 6 observer](../../../web/scripts/sync-v2-render.mjs). Every timed addition required one automatic native refresh, one patch, the authoritative HTTP check and the visible register cell. No manual sync, second edit or reload assisted delivery. Each percentile uses nearest rank. The 1,000 ms goal starts at a successful commit response and the 2,000 ms goal starts at the local save. The owner had already downloaded the budget. In the eight-account run the other six recipients ran native listeners.

| Accounts | Rows | Commit to visible cell median / p95, ms | Save start to visible cell median / p95, ms |
| ---: | ---: | ---: | ---: |
| 2 | 1,000 | 89 / 94 | 612 / 615 |
| 2 | 10,000 | 141 / 154 | 707 / 739 |
| 2 | 50,000 | 381 / 415 | 1,231 / 1,289 |
| 8 | 50,000 | 564 / 632 | 1,436 / 1,506 |

On the two large runs the commit-to-native-response p95 was 339 and 553 ms. Native-response-to-visible p95 was 96 and 101 ms. The percentiles are independent. An earlier iteration also passed both large runs at 383 / 1,240 ms and 601 / 1,481 ms respectively for the two p95 goals. In one separate 1,000-row trial with live frames silently suppressed after connection, HTTP repair started at 25,088 ms against a 35,000 ms limit. The cell appeared at 25,195 ms.

Use the [Stage 6 build and fixture instructions](stage-6.md#repeat-locally) with the same optimized first-party Rust packages, development dependencies and desktop production build. Run the following sequentially with `URBUDGET_QA_URL` unset and the disposable local Chromium profile. The additional assertion makes a full reload fail the test even on a fast machine.

```sh
for pair in 2-1000 2-10000 2-50000 8-50000; do
  node web/scripts/sync-v2-instances.mjs --sharing --rendered --samples 20 \
    --accounts "${pair%-*}" --sharing-size "${pair#*-}" --discard-fixture \
    --enforce-targets --require-deltas
done
node web/scripts/sync-v2-instances.mjs --sharing --rendered --silent --sharing-size 1000 \
  --discard-fixture --enforce-targets --require-deltas
```

## Native catch-up and review

The [mixed workload](../../../web/scripts/sync-v2-sharing.mjs) used 50,000 transactions, 15 status edits and five additions per row. It waited on each reader's own automatic sync, sampled database tokens and checked every timed transaction on every reader. The single-account case uses two devices. These observations stop at the last reader database. The separate desktop test above measures display. The first mixed run overlapped briefly with the silent repair and older-host fallback checks.

| Accounts | Commit to last reader median / p95, ms | Save start to last reader median / p95, ms | P95 encrypted upload, bytes | P95 wakes / HTTP requests |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 265 / 276 | 997 / 1,112 | 368 | 2 / 8 |
| 2 | 272 / 279 | 1,025 / 1,133 | 368 | 4 / 14 |
| 8 | 493 / 543 | 1,245 / 1,416 | 368 | 10 / 38 |

The review followed each receive from verified remote ancestry through the saved revision, hidden fields, pending work and the open view. Core tests cover appending alongside an update, inserting in the middle, deletion, changing access while locked, a second connection writing without bumping the revision, a missed transition, reopening and equivalence with the light snapshot. Client tests cover incompatible replies and token mismatches. A large merge or a catch-up spanning multiple commits can still require full work. The new path never treats a notification as proof of content or clearance to read a budget.

### In-place compatibility check

The [previous-reader case](../../../web/scripts/sync-v2-sharing.mjs) ran against Stage 6 at `258643e9`. The owner started with that build and an editor joined from Stage 6.1. Both made additions. The editor published while the owner's first edit was still pending. The owner upgraded in place, reconciled, made a third addition, returned to Stage 6 with it pending, reconciled and upgraded again. The local identity, each participant's private fields and exactly one copy of each transaction survived each switch. This exercises the service and local database boundary. The OS installer and secure credential migration still need their own check.

```sh
# Use local sync_qa executables built with the Stage 6 command.
SYNC_QA_PREVIOUS="$STAGE6_BINARY" SYNC_QA_LOCAL_BINARY="$STAGE61_BINARY" \
  SYNC_QA_ONLY="shared budget upgrades in place" \
  node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture
```

### Local verification

| Surface | Results |
| --- | --- |
| Worker and protocol | 547 Worker tests and 9 delivery and state checks passed. The migration and isolation probes passed. |
| Separate clients | 72 household checks across four delivery modes, a persistent rollback rehearsal, the previous-reader case, eight targeted wire and upgrade cases, 20 preflight cases and six legacy and HTTP checks passed. |
| Rust on macOS | 2,223 regular workspace tests passed plus all eight opt-in benchmarks. The macOS host passed 12 regular tests and three opt-in benchmarks, including 50,000 transactions with loans. |
| Desktop | Production build passed. 1,819 UI tests passed and one was skipped. The rendered results above use a separate headless Chromium profile. |
| Linux | Offline arm64 Docker passed 1,748 library tests with two benchmarks skipped. The x86-64 core cross-check passed. |
| Windows | The x86-64 MSVC core cross-check passed. This Mac lacks Windows SDK headers and a Windows runtime for the full service and installed host. |
| Android | 914 JVM tests and the isolated emulator exchange passed. |
| iPhone and iPad | Each simulator suite had 720 passes and three skips. The opt-in peer case also passed separately on both simulators. |

The [mobile peer](../../../web/scripts/sync-v2-mobile-peer.mjs) accepted the invitation, edited the budget name and then added a transaction in a separate commit. Each mobile test required a versioned patch for the transaction, applied the refresh in the repository, compared the result with a fresh light snapshot and verified withdrawal. These tests check correctness. They do not measure mobile paint time.

The host ran out of temporary disk space during verification. The affected history, library and edit-cost suites passed on retry after removing generated binaries. The interrupted normal-pacing and remaining protocol checks ran again on a fresh local Worker. Build and protocol work were kept out of the large rendered timing runs.

### Release boundary

Keep the [remaining Stage 6 gates](stage-6.md#release-blockers). Repeat the measurements on installed release builds, including native desktop WebViews, Windows, physical phones and tablets. Check signed upgrades, vaults, suspension, memory and battery, full checkpoints, near-limit uploads, hosted costs and rollback, independent review, and the unresolved storage and recovery decisions before external sharing. No rollout settings were changed.

## Follow-up · Small edits and compatibility

The desktop now applies a complete assignment record, including extension fields, even when the amount is unchanged. The previous desktop implementation skipped that case in the [shared fixtures](../../../shared/fixtures/patch-cases.json). All 18 cases now run on desktop. No stored format changed.

Desktop and Swift avoid indexing the whole register to replace one row. Larger edits index the writes, append new records in their original insertion order and take the last value for each key. Android already had a dedicated path for a single upsert. This follow-up leaves Android code unchanged. Desktop also checks for updates and tail additions before building the general diff indexes.

With 50,000 synthetic rows, the median time to apply a single update at index 48,000 changed from 2.56 to 0.33 ms in Node, 5.57 to 0.54 ms on the iPhone simulator and 5.72 to 0.59 ms on the iPad simulator. Desktop diffing for that update went from 10.37 to 0.53 ms. These are isolated patch operations with the old and new implementations alternating after warm-up, 36 samples each in Node and 30 in optimized Swift. They exclude sync, decoding and display.

The desktop production build and 1,823 UI tests passed. The opt-in typing benchmark was skipped. Six Rust patch tests passed. Node and standalone Swift on each simulator matched the previous transaction behavior across 5,000 generated cases including mixed deletions, reordering and repeated writes. The Swift comparisons used the app's JSON and patch sources directly. The full Apple app suites above precede this follow-up.

The local desktop observer saw exactly one patch for each of 20 saves per row at 50,000 transactions. The repeated payee case ran alongside the desktop tests. Differences between runs can include machine load.

| Operation | Accounts | P95 commit to visible, ms | P95 save start to visible, ms |
| --- | ---: | ---: | ---: |
| Append | 2 | 374 | 1,265 |
| Append | 8 | 584 | 1,453 |
| Edit an existing payee | 2 | 358 | 1,180 |

Use the same local setup with the following command. The first change moves the row into view. Later saves change only its payee. The caller sends the fields it edited and an empty list of removals, matching the desktop register. Sending a whole replacement without the bank identifier drops the match, as observed in an initial test setup. The harness checks row count, identity, bank match and the owner's original imported payee outside the timing interval.

```sh
node web/scripts/sync-v2-instances.mjs --sharing --rendered --edit-existing \
  --accounts 2 --sharing-size 50000 --samples 20 --discard-fixture \
  --enforce-targets --require-deltas
```
