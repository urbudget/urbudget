# Stage 6.7E · Private payees, manual clearing and shared memos

23 December 2026 · [Implementation plan](stage-6.7.md) · [Previous qualification](stage-6.7d.md) · Local baseline `3a149743`

**Conversion stays disabled.** Only disposable core tests can write storage 6 with writer 15, convert a copy or roll it back. The app, maintenance tool and QA service continue to use the existing storage and wire formats. This stage qualifies the next subset of edits for a later integration decision. It does not change the memory cost of a normal app upload.

## Which edits qualify

The [single-row executor](../../../crates/urbudget-core/src/ordered_edits/effects/posting.rs) starts from the verified open register, the original action and the actual saved row. It checks the row, usage, all affected writer paths, replayed result and reversible evidence. A transaction must already exist, have one regular split and have no transfer leg. An additional command, a different action version, a changed lifetime or an unaccounted write takes the edit out of this path.

| Edit | Conditions for the trial |
| --- | --- |
| Private memo or payee | A single named text decision with no extra transaction or split fields. An explicit same-value save still records the decision and its new owner. A payee change on a bank-enriched row uses full execution. |
| Private clearing | A single source-account transition between cleared and uncleared. Reconstruct the manual posting evidence and require exact equality. Reconciled rows, imports, locks, additional evidence and schema adoption use full execution. In the test the first explicit un-clear advances the budget schema from 2 to 4. Later supported transitions can use the small path. |
| Shared memo | An owner or editor with an unchanged verified audience and personal record. Only the memo can change. Existing bank wording and unfamiliar fields can remain on the row. Shared payees and clearing use full execution. |

The existing complete publishers and receive paths remain available for batches, merges, Undo, imports, schedules, loans, bank matching, insertions, deletion, reordering, transfers, multiple splits, unsupported shapes and checkpoint boundaries. A failed authorization, changed evidence or unresolved personal update blocks a new send. Authorize again or finish personal sync first. Full execution cannot override these checks.

## Local state and the recipient

The [visibility checks](../../../crates/urbudget-core/src/sync_storage/journal/history/visibility.rs) compare the complete personal projection and settlement with the stored personal record on a cold read. Relearning the visible projection must be stable, and joining it back must produce the original budget. The window retains a fingerprint of the record and learned field names. Its SQLite proof includes the confirmed head, connection change count, schema and data versions. Changed evidence or a restart invalidates reuse.

Local execution always runs with the complete touched row. A separate filtered execution must reproduce exactly the same public memo page and original decision. The recipient replays it against the filtered parent and writer map. A separate join verifies that the person's fields survive. Only the local execution supplies the saved patch and ownership changes. The complete comparison also checks untouched rows and writer paths, including a private bank writer and an unknown field learned from a newer peer.

The trial journal carries an optional audience binding. Private records omit it, preserving the Stage D representation. For sharing it binds the resource, grant, role, write revision, roster, epoch, personal stamp, key identifiers and personal fingerprint. It carries no decryption keys. A separate authorization is required at planning, freeze, reservation and retry, including a previously reserved sequence. The trial models the service's verified authority with a fixture. A stored binding alone can never authorize a send.

The [service comparison](../../../crates/urbudget-services/src/cloud/v2/publish/memo_comparison.rs) uses ordinary files and the real sharing, key and personal-first paths. With `SYNC_QA_COMPARE_POSTING=1`, it checks the actual proof, decrypts the original sealed payload and compares the delta or full payload with the independently replayed result. Only the ordinary request is sent. The peer tests count uploads and verify the visible bank matches while the owner retains import history, original wording, bank links and assistant notes.

## Upgrades and crash recovery

* The local Worker ran the previous-app exercise with six earlier builds from Stages 6.4, 6.5, 6.6, 6.7A/B, 6.7C and 6.7D. It checked a previously open old writer, a cold old open, clean downgrade and a peer across a lost reply. All six peers also received the new payee and clearing fixtures on ordinary files. The conversion preflight still refuses shared files. Shared tests add access and personal state to an already isolated trial file.
* The crash matrix ran 99 child process exits. Payee, clearing, shared editor memo and private memo each have 20 exits from preparation through sequence and journal cleanup. The remaining 19 cover full checkpoints, gaps, rejection and cancellation. Recovery matches the exact original operation and receipt, preserves later edits and checks the final ledger and writer map.
* Locking before a first or repeated reservation blocked delivery. Changing trust, role, write revision, roster, grant, epoch, identity, rotation, pause state or the personal record failed closed. Equal personal stamps with changed private values or learned visibility were insufficient. An authenticated acceptance recorded before demotion could still settle the pinned prefix. The later unsent edit survived.
* After 31 shared appends the next edit required a full checkpoint. Reopening between receipt and promotion preserved the entire binding and personal record. The following edit used the small path again. Undo after reopening restored the prior ledger through the complete publisher for each new operation.

## What the small path costs

The following values are cumulative Rust bytes allocated per edit on macOS ARM64 with a fixed touched row, accounts and categories. Each cell is the median of three fresh-process means, six deliveries per mean after priming. The deterministic sparse fixture keeps the initial writers fixed. The dense fixture adds a separate memo writer to every other transaction. Shared runs add private bank wording to one in four unrelated rows.

| Edit | Writers | Save at 50k | Delivery at 500 | Delivery at 5k | Delivery at 50k | Full resolution at 50k |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Private payee | Sparse | 46,485 | 234,360 | 234,360 | 234,361 | 37,304,177 |
| Private payee | Dense | 46,486 | 234,362 | 234,364 | 234,365 | 57,776,033 |
| Private clearing | Sparse | 154,916 | 473,639 | 473,641 | 473,641 | 37,407,637 |
| Private clearing | Dense | 154,917 | 473,654 | 473,656 | 473,658 | 57,879,493 |
| Owner memo | Sparse | 48,172 | 422,322 | 422,331 | 422,329 | 89,072,081 |
| Owner memo | Dense | 48,173 | 422,335 | 422,348 | 422,343 | 145,033,697 |
| Editor memo | Sparse | 48,177 | 422,349 | 422,355 | 422,358 | 89,072,082 |
| Editor memo | Dense | 48,178 | 422,359 | 422,368 | 422,371 | 145,033,698 |

The comparison column measures one complete reference resolution at the same parent, including reading and settling personal data for sharing. Warm delivery measures planning through cleanup with real SQLite transactions, the library sequence, a synthetic sealed payload and an idempotent receipt. The save is measured separately. The reference excludes delivery. Neither measurement includes the actual network, encryption, SQLite's allocator, UI or peak resident memory. The service comparison checks real encryption separately.

Across all 24 paired runs, growing the register from 500 to 50,000 transactions changed combined mean save and delivery allocations by at most 13 bytes at fixed edit size. All 432 measured edits completed on the trial path. This deliberately eligible workload gives no estimate of the fraction of everyday edits that will qualify.

The ordinary private memo control used 40,435 save bytes and 230,197 delivery bytes at 50,000 rows. It cloned one transaction per warm edit and recorded zero cold reads. For shared memos the cold personal data read grew from 6,416 to 64,666 to 669,666 bytes. Warm runs read no complete personal record and decoded no complete confirmed parent. Mean allocations attributed to settlement, filtering and joining were 1,376, 6,366 and 801 bytes respectively per shared edit. These measurements include the independent recipient check. Cold verification, the history checkpoint and full replay can still scale with the ledger. The editor can scan rows for an ID, so flat allocation does not establish constant CPU time.

## Platform review

The changed journal reader lives in the shared Rust core. The test writer has no bridge entry point. The desktop sync API, iOS foreground and background coordinator, Android native service, Worker resource checks and wire schema are unchanged. The app tests below exercise the existing publisher. The isolated writer runs in core tests on macOS and Linux.

| Surface | Local results |
| --- | --- |
| macOS ARM64 | Workspace 2,297 passed, 16 ignored. Tauri 12 passed, three ignored. The existing unused `StoreInstallStatus` warning remains. The focused suite passed 35 with six opt-in tests. |
| Linux ARM64 | Network-disabled Docker. Core 1,428 passed, services 389 and transport three. Ten ignored. |
| Other targets | Core checks passed for Windows MSVC and Linux x86-64. The Android x86-64 and iOS ARM64 Rust adapters compiled. Windows runtime behavior is unverified. |
| Desktop and web | Desktop build, 1,824 UI tests with one skip, 547 web tests, ten delivery and state checks, strings and the local protocol model passed. |
| Android | 915 JVM tests passed on a forced rerun. The ARM64 emulator lifecycle test and household peer exchange passed. |
| iPhone and iPad | Each simulator completed 724 tests with three skipped and zero failures, then passed a separate local peer exchange. |
| Local Worker | 89 sharing checks, 26 legacy and preflight checks, 133 structural, action, ordering, execution, decision and atomic checks, plus eight tagged upgrades passed. Stored and replayed 52,428,799 and 52,428,800 bytes. Migration, reset and rollback fixtures passed. |
| Mixed workloads | Both 50,000-row cases passed. One alternated owner and editor with private data, the other alternated devices across restarts. |

The rendered tests used Chromium with the local Worker, 50,000 transactions and 20 samples per scenario. All required incremental delivery. All met the p95 targets of one second from commit and two seconds from save. Concurrent qualification work varied across runs, so use these as threshold checks.

| Rendered scenario | Commit to paint p95 | Save to paint p95 |
| --- | ---: | ---: |
| Edit existing, two accounts | 153 ms | 1,053 ms |
| Insert, two accounts | 256 ms | 1,409 ms |
| Insert, eight accounts | 239 ms | 1,090 ms |

## Reproduction

Use a populated local Cargo cache. The first command runs the focused suite. The second runs the isolated allocation fixture, first with sparse writers and then with a writer for each unrelated transaction.

```sh
cargo test --locked --offline --manifest-path crates/Cargo.toml -p urbudget-core \
  --lib store::confirmed_trial
posting_cost() {
  cargo test --locked --offline --manifest-path crates/Cargo.toml -p urbudget-core \
    --features history-allocations --lib \
    --config 'profile.test.package.urbudget-core.opt-level=3' \
    store::confirmed_trial::cases::delivery::eligibility_tests::posting_cost \
    -- --ignored --exact --nocapture
}
unset URBUDGET_QA_DENSE_WRITERS
posting_cost
URBUDGET_QA_DENSE_WRITERS=1 posting_cost
```

For the sealed comparison, use the [local service setup](stage-6.7c.md#reproduction). Set `SYNC_QA_LOCAL_BINARY` to the current QA example and `SYNC_QA_PREVIOUS` to an earlier compatible QA binary. The [Stage D compatibility recipe](stage-6.7d.md#reproduce) also applies.

```sh
SYNC_QA_COMPARE_POSTING=1 SYNC_QA_ONLY='posting audit' \
  node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture
```

## Decision

Keep conversion disabled. The next integration step is to supply a freshly verified service authorization to the trial planner, connect the real encrypted operation and receipt to a disposable library, then repeat the lost-reply, locked-device, revocation and comparison tests through that single path. Keep an independent complete publisher available for checkpoints and unsupported edits. Preserve both journal readers and finish outstanding operations on their original format.

A release would still require a library-wide conversion lock, verified backup restoration, an explicit policy for shared file conversion and rollback, Windows file replacement and locking tests, and physical-device suspension, storage pressure and power-loss tests. Measure complete process memory, CPU, WAL growth, lock time and long mixed sessions on that integrated build. The warm allocation fixture cannot establish those results.
