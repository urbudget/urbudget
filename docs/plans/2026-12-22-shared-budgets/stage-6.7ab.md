# Stages 6.7A and 6.7B · Publication review

**Local qualification · 23 December 2026** · [Follow-up qualification](stage-6.7-qualification.md) · [Plan](stage-6.7.md) · [Original cost review](stage-6.7-review.md) · [Stage 6.6 journal](stage-6.6.md)

**Decision.** Keep the duplicate-read removal and safe totals reuse. Keep the limited publisher in tests. The comparison found no differences in its eligible cases. A one-row calculation can be small, but loading its inputs, checking the parent, compacting received edits and replacing the checkpoint still cost work proportional to the budget. No file conversion, protocol change, public rollout or Stage 6.7C work is included.

## What changed in the apps

* The [service](../../../crates/urbudget-services/src/cloud/v2.rs) can route a current, active, dirty budget with queued edits using a [small header](../../../crates/urbudget-core/src/sync_storage.rs) and a personal stamp. The normal sender loads the full binding once under the store lock. It checks the selected head, identity, revision token, same-connection changes, grant, role and personal state. After a personal upload, it plans again from fresh state. A stale route queues reconciliation. The hint cannot authorize or freeze anything. At 50,000 transactions, the [earlier fixture](stage-6.7-review.md#what-one-memo-edit-costs) measured the eliminated binding load at 36.8 MiB of cumulative Rust allocations for private budgets and 41.2 MiB for shared budgets, before the personal read.
* Missing identity, changed incarnation, lifecycle work, upgrade holds, drafts, legacy edits without a queue, prepared uploads and catch-up stay on the established paths. The service still checks the delivery slot and access. Freeze still compares the exact parent and queue under an immediate transaction. Neither the header nor a cached total is durable evidence.
* [Register receipt](../../../crates/urbudget-core/src/store/register.rs) can retag a valid numeric summary only after commit. The exact local before and after projections, including restored personal fields, must match after substituting memos. Changed order, membership, schema or another field invalidates reuse. The prior token must match, and the next lookup still requires the same month, reference month and day. A missing summary is calculated normally. Rollback leaves the previous summary intact.

## What the tests prove

The [comparison](../../../crates/urbudget-core/src/ordered_edits/effects/comparison.rs) accepts one current-format, unconditional private memo on an existing simple transaction. It checks the exact decoded operation, original lifetime, durable queue, full revision cut, parent and saved projection. It declines guarded and legacy actions, repeated lifetimes, complex rows, batches, drafts, gaps, pending requests and changes in visibility. Stale evidence or a difference fails the comparison. Tests count both admissions and fallback reasons.

The candidate uses the existing interpreter with the touched transaction, reference tables and [writer dependencies](../../../crates/urbudget-core/src/ordered_edits/actions/owners.rs), including inherited owners and displaced descendants. [Recipient replay](../../../crates/urbudget-core/src/ordered_edits/effects/register.rs) validates the effect against the untouched capacity and amount contribution. The independent audit applies the patch and writer changes to the complete parent. It compares order, full state, saved state, writers, traces, outcomes, restored owners, reversals and notices. The [wire check](../../../crates/urbudget-services/src/cloud/v2/publish/memo_comparison.rs) recomputes the proof from the durable action, checks checkpoint selection and compares the actual decrypted plaintext byte for byte. Only the normal publisher seals and submits a request. The oracle deliberately materializes the complete checkpoint. It provides no incremental sizing guarantee.

* The [core tests](../../../crates/urbudget-core/src/sync_storage/tests/upload/comparison.rs) cover A → B → A → A through restart, duplicate receipts, an equal write by another device followed by Undo, ancestor and descendant writers, stale owners, missing and recreated targets, 5,000 and 5,001 byte memos, and changes reversed on the same and a second SQLite connection. A direction change after an actual receipt reuses the summary and still performs one compaction.
* The [two-service case](../../../web/scripts/sync-v2-sharing.mjs) required four successful comparisons and four uploads, including the same-value write. With a lost commit reply and a later edit to the same row, Stage 6.6 resumed this build's journal and this build resumed Stage 6.6's. Only the later edit needed a new commit. Both devices converged.
* A pre-journal reader still refuses a pending incremental upload. At 50,000 rows the prepared request and evidence occupied 3,860 bytes. Expanding it with the existing offline downgrade command produced 12,220,528 bytes. Finish sync before downgrading and follow the [6.6 rollback procedure](stage-6.6.md#upgrade-and-rollback). No new migration runs on open. The compatible restart test also recovered a lost response to an approximately 52.21 MB checkpoint in both directions. The Worker stored and replayed 52,428,799 and 52,428,800 bytes.

## Where a memo save spends memory

The [register fixture](../../../crates/urbudget-core/tests/register_memory.rs) measures cumulative Rust allocation requests in bytes, including memory freed during the call. It excludes SQLite's native heap. A cold summary means the file is open with no previously calculated totals. The repeat follows an accepted local edit. The switch follows a second accepted local edit and an incoming memo on the same connection. The final receipt is applied after reopening. Each shared fixture has a personal field on every tenth transaction.

| Local authoring | Private 500 | Private 50,000 | Shared 500 | Shared 50,000 |
| --- | ---: | ---: | ---: | ---: |
| First save after receive, cold summary | 869,031 | 71,138,022 | 917,942 | 75,821,833 |
| Repeat with no incoming edit | 26,337 | 26,337 | 27,431 | 27,431 |
| Switch with a reusable summary | 685,578 | 53,852,541 | 734,674 | 58,536,537 |

At 50,000 rows the cold calculation allocated 17,286,194 bytes. Both warm cases skipped it. The switch still compacted the receive suffix, costing about 53.83 MB private or 58.51 MB shared. This is the main remaining cost of that local save. A failed or unsupported receive cannot extend the summary's lifetime.

### Publication and receipt

The [counters](../../../crates/urbudget-core/src/test_support/sync_metrics.rs) use static phase names. Timings are inclusive elapsed time for one local run, rounded below. A nested phase can contribute to several rows. Do not sum them. The core fixture uses a one-byte sealed-body stand-in and synthetic receipts. The service fixture separately exercises the real encoder.

| Repeat at 50,000 rows | Private allocated bytes | Shared allocated bytes | Private and shared ms |
| --- | ---: | ---: | ---: |
| Parent reads combined, sender and acknowledgement | 77,244,960 | 86,404,960 | 76.5 / 79.6 |
| Personal read | 0 | 3,970,661 | <0.1 / 0.9 |
| Personal settlement | — | 4,391,627 | — / 6.7 |
| Full resolution | 36,501,255 | 72,783,032 | 39.9 / 57.9 |
| Limited calculation only | 97,370 | — | 0.14 / — |
| Freeze including parent and execution checks | 2,460,394 | 2,462,188 | 60.9 / 62.3 |
| Acknowledgement including reconstruction and replacement | 53,850,035 | 58,531,161 | 142.1 / 145.5 |

The ordinary repeat decoded the full binding twice in total, once to publish and once to acknowledge. A direction change required a third decode for compaction. Streaming comparisons and journal parent digests still read data even when allocations are small. The private resolver clones the ledger for execution and replay. For shared budgets the audience filter produced three full projections, including the recipient replay input. The comparison has its own setup and full audit outside the limited interval. Retrieving a prepared request after restart stayed below 18 KiB of Rust allocations in both fixtures.

Acknowledgement serialized 10,439,639 private or 10,539,639 shared binding bytes for the repeat. Switching direction required two replacements totaling 20,879,262 or 21,079,262 bytes. The 50,000-row private database plus SQLite sidecars grew from 40,926,336 to 51,387,520 bytes on the first local save. The repeat reused that footprint. File size does not measure pages rewritten. The counters report logical record sizes and selected scan and clone counts, without logging paths, fields, keys, identifiers or contents.

The [service allocator test](../../../crates/urbudget-services/tests/publish_memory.rs) starts with a writer on every memo. The candidate examined one writer at each size, after decoding the existing map. Version 31 produced a delta and 32 a checkpoint. Escaped text, the actual proof and the opened bytes matched.

| Transactions | Parent read bytes allocated | Full resolution | Limited calculation | Encoder | Checkpoint bytes counted |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 500 | 390,113 | 640,721 | 97,340 | 484,440 | 120,359 |
| 5,000 | 5,150,257 | 5,625,701 | 97,340 | 484,436 | 1,208,359 |
| 50,000 | 44,707,529 | 54,756,453 | 97,340 | 484,440 | 12,178,359 |

For separate process-level measurements, macOS `/usr/bin/time -l` reported 4.16 s user CPU, 0.72 s system and 447.7 MiB maximum RSS for the complete core fixture. The service fixture used 0.51 s user, 0.12 s system and 167.4 MiB maximum RSS. Each includes setup and multiple cases. These results cannot predict a phone's peak or an end-to-end incremental publisher.

## Foreground delivery and longer sessions

The production desktop frontend ran in local Chromium against 50,000 transactions. Each of 60 saves used one native read and one incremental window patch. All scenarios met the p95 targets of 1 second after commit and 2 seconds end to end.

| Scenario | Accounts | Commit to paint p95 | Save to paint p95 |
| --- | ---: | ---: | ---: |
| Edit an existing payee | 2 | 108 ms | 919 ms |
| Add a transaction | 2 | 152 ms | 986 ms |
| Add a transaction | 8 | 227 ms | 1,031 ms |

The separate service comparison used fresh local processes, 50,000 transactions, one editor adding a transaction every fourth save and clearing an existing one otherwise, and one receiving owner. Both builds verified the final budget and the receive suffix. RSS samples are approximately 100 ms apart and include startup and checkpoints. The comparison mode was off. The builds ran sequentially within each pair. Some qualification and compilation work overlapped the runs. These are observations from a shared machine.

| Pair | Build | Saves | Owner peak MiB | Editor peak MiB | Commit to catch-up p95 ms | Save to catch-up p95 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | 6.6 | 96 | 777.0 | 777.6 | 156 | 944 |
| 1 | 6.7A | 96 | 698.4 | 662.2 | 159 | 910 |
| 2 | 6.7A | 32 | 745.1 | 898.3 | 159 | 990 |
| 2 | 6.6 | 32 | 777.7 | 844.1 | 153 | 1,043 |
| 3 | 6.6 | 32 | 779.3 | 785.5 | 157 | 1,005 |
| 3 | 6.7A | 32 | 711.2 | 729.4 | 153 | 973 |

Owner peaks and end-to-end p95 were lower in all three pairs. Commit-to-catch-up time moved by a few milliseconds in both directions. Editor RSS was lower in two pairs and **54.2 MiB higher** in the reversed pair. The editor sends in this workload and the owner receives. The direction and size of the owner's change cannot be attributed to a sender optimization from these runs. Keep editor variability open. The comparable Stage 6.6 runs on this machine also differ from the [earlier results](stage-6.6.md#repeated-saves).

## Platform and upgrade review

* **Desktop and Worker.** The macOS workspace passed 2,262 tests with ten ignored. The Tauri host passed 12 with three ignored. The desktop production build succeeded, and 1,824 UI tests passed with one skipped. The Worker passed all 547 tests and nine separate delivery and diagnostic tests. Migration and household model checks passed. The only web change is a local test fixture.
* **Linux and Windows.** Linux ARM64 passed 1,785 library tests with four ignored in a network-disabled container. The Rust core compiled for Linux x86-64 and Windows MSVC. The Windows desktop runtime was not exercised.
* **Mobile.** Android passed 915 JVM tests. The iPhone and iPad simulators each ran 724 tests with three skipped and no failures. Both and the Android ARM64 emulator completed a real local sharing exchange with a desktop service. The Rust adapters compiled for Android x86-64 and iOS ARM64. The app dependency trees for both mobile platforms and Tauri excluded the test-support features.
* **Protocol.** All 21 existing household cases passed with live updates disabled, in shadow, in live mode and with delayed saves. The separate private memo comparison passed in all four modes. The rollback rehearsal, 26 baseline scenarios and eight upgrade cases passed, including older readers, personal fields, hold release and receipt recovery. All 25 structural, 29 action, 14 ordering, 21 execution, 28 decision and 16 atomic cases passed.
* **Remaining risks.** The synthetic cases cannot establish how often real users make eligible edits. Physical mobile peak memory, battery, background suspension, native Windows behavior, hosted traffic and public deployment remain unqualified. Preserve the [release blockers](stage-6.md#release-blockers). Before a storage change, require representative traces, device measurements, a reader-first design and independent interruption and downgrade tests.

## Reproduction

Run the two dedicated Rust executables in a local checkout with the locked dependencies cached. Phase measurements below used optimization level 3 for the two first-party packages. The diagnostic feature is enabled through test dependencies.

```sh
cargo test --locked --offline --manifest-path crates/Cargo.toml \
  -p urbudget-core -p urbudget-services --features urbudget-services/keyring \
  --config 'profile.test.package.urbudget-core.opt-level=3' \
  --config 'profile.test.package.urbudget-services.opt-level=3' \
  --test register_memory --test publish_memory -- --nocapture
```

For the two-device comparison, use the [local QA binaries](stage-6.6.md#reproduction) and a loopback Worker. Point `SYNC_QA_LOCAL_BINARY` at this build and both `SYNC_QA_JOURNAL_PEER` and `SYNC_QA_PREVIOUS` at Stage 6.6 for this one filtered case. The separate pre-journal downgrade case still requires Stage 6.5 as its previous reader.

```sh
unset URBUDGET_QA_URL
SYNC_QA_COMPARE_MEMO=1 SYNC_QA_ONLY="private memo comparison" \
  node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture
```

Leave `SYNC_QA_COMPARE_MEMO` unset for the timing runs. Use the [Stage 6.6 workloads](stage-6.6.md#reproduction) with 50,000 rows. Use the same suffix check for both builds and alternate run order.
