# Automatic sync and Rust engine qualification

21 December 2026 · [Design](README.md) · [Acceptance criteria](acceptance.md) · [Protocol](../../../web/SYNC_V2.md)

**Keep production promotion and real-time delivery off.** The review reproductions pass in local tests. This is a working-tree candidate. There is no signed release, remote migration, staging approval or production change.

## What changed

| Phase | Implementation and evidence |
| --- | --- |
| 1. Baseline | The [earlier reproduction](../2026-12-21-sync-architecture-audit/recheck/README.md) recorded a $120 allocation from $100. The 19 cases now live in the [maintained execution suite](../../../web/scripts/sync-v2-execution.mjs). The SQLite regression runs in [atomic operations](../../../crates/urbudget-core/tests/atomic_operations.rs). The baseline source manifest covered the shared engine and native clients. A complete pre-change release performance baseline was unavailable. |
| 2. Funding and history | The sender resolves the pending prefix on the verified parent once. It collects forward writes, previous owners and private reversal evidence together. A matching receipt promotes the evidence. Rejection plus verified absence permits withdrawing an isolated pair. Redo reissues a withdrawn relative move with a fresh ID. |
| 3. Writers | [Commands](../../../crates/urbudget-core/src/commands.rs) and the [38 workflow variants](../../../crates/urbudget-core/src/workflows.rs) classify operations. The indexed status writer checks the affected posting. Linked and local command saves verify the result against execution. Explicit equal settings, clears, funding and dated decisions claim ownership. Transfer conversion records the underlying leg status before bank evidence. Card creation carries its payment dependency. |
| 4. Delivery and hosts | Format 10 supports exact-parent resolved writes and checkpoints with writer maps. The SQLite ordered writer floor is 13. [Migration 0024](../../../web/migrations/0024_sync_effects.sql) preserves earlier readers' input and protects converted heads. A keyed edit, Undo, Redo or recovery can repeat the identical request after a lost or malformed reply. SQLite commits its receipt with the local change. [Diagnostics](../../../web/scripts/sync-v2-state.mjs) expose the frozen and accepted outcomes without before-values. |
| 5. Retirement and qualification | Removed diagnostic-log inverse partitioning. The promoted reader installs [mechanical effects](../../../crates/urbudget-core/src/ordered_edits/effects.rs). Earlier streams keep compatibility readers. The local Worker enables format 10. [CI](../../../.github/workflows/sync-v2.yml) runs the matrix on the three desktop OS families. This local run did not dispatch CI. |

## Review findings

| Finding | Observed result |
| --- | --- |
| Disconnected Undo | With Dining at $100, the peer's $20 move survived. Dining finished at $80, Coffee at $20 and Food at $0. An isolated rejected pair left no extra movement. Same endpoints and an intervening memo are covered. |
| Accepted response lost | The proxy discarded a successful server reply. A later unrelated memo allowed one compensating reversal. A later identical write to the protected cell preserved both legs. |
| Transfer conversion | The two arrival orders preserve a valid posting and allow the next purchase. A matching bank claim no longer creates a manual clearing decision. |
| Retired card | Both arrival orders preserve the independent purchase, required account and one valid payment link. |
| Host replies | Tests distinguish a present null or false result from a structured refusal. The service tests repeat a committed request after reopening. Each supported adapter has a malformed-reply or interrupted-write test. |
| Equal assignment and history | Zero and equal re-entry are explicit decisions. After an initial 100, sets to 130 and 120 leave 120 and record +30 and −10. |
| Category replacement | The trace names the earlier owner of consumed funds. A large synthetic case checks both lines in each of 10,000 changed transactions. |

## Results and limits

The suites overlap. Counts are per environment and should not be added together.

| Environment | Observed tests |
| --- | --- |
| macOS ARM64 Rust workspace | 2,133 passing tests, six opt-in timing tests exercised separately. The optimized atomic operations suite passed all 33 including both benchmarks. |
| Linux ARM64 | 1,424 passed in a network-isolated container across the core library, atomic operations, ordered storage, ordered edits and sync changes. Three timings excluded. The last page-cut case and replacement benchmark were added afterward and run on macOS. |
| Desktop | 1,788 UI tests passed. The opt-in register typing benchmark was skipped. TypeScript build check passed. Five macOS Tauri tests passed. Windows MSVC and Linux GNU x86-64 core and test targets passed type checks. These checks did not link or execute the desktop apps. |
| Apple | iPhone and iPad simulator runs each reported 689 tests, two skipped and zero failures. The opt-in typing and search workload tests require a separate generated workload. |
| Android | 876 unit tests passed. The isolated QA package passed its native lifecycle and reconnect test on a read-only emulator. |
| Worker | 470 tests and TypeScript checks passed. The tests cover 512 IDs, rejection of 513, payload limits, conversion, receipt lookup across version 33, disablement, trash and restore. The separate workerd D1 and R2 test passed migration, interrupted upload, replay and writer fencing. |
| Delivery | 21 scenarios per mode with effects on or off and live hints on or off, 84 successful runs. Additional suites passed 25 structural, 16 atomic, 29 action, 14 ordered and 15 WebSocket cases. Bank claim replay produced identical rows and owners as one page and as separate pages. The diagnostic privacy test passed. |

### Interruption and performance

- The two-writer model uses seeds 0 through 31. The three-writer model uses seeds 1 through 32. The SQLite test at the 511, 512 and 513 boundaries forces a rebase, publication cut and reopen. The last reversal restored the actual earlier memo and preserved the 511th payee write.
- On this Mac the optimized synthetic queue test measured a single insertion after 1, 1,000 and 10,000 pending saves at 0.607, 0.622 and 0.899 ms. Each number is one sample and excludes setup. The optimized 10,000-posting replacement took 442 ms locally and 709 ms to execute and verify. Its raw effect page was 8,028,001 bytes and raw state with writers was 11,898,166 bytes. These are uncompressed measurements.
- Debug timing tests exercised 12,240 imported transactions and calculations on 50,000 transactions. Returning a full movement history grew the ordinary assignment reply from 37,793 bytes at zero prior movements to 891,175 bytes at 5,000. This is a remaining performance cost. Release phone latency, peak memory, the largest supported real import and retained storage under a long history still need measurement.

### Remaining release gates

1. **Writer coverage.** Some generated domain commands still use normalized before and after rows to materialize writes. Full projection checks and per-group copies can be costly. The suite does not prove omitted, equal, changed, deleted and repeated values for every nested writer and extension. The old snapshot and history patch entry points remain for compatibility. Do not infer missing predecessor values from a restored receipt. The current conservative result for a queued reversal without same-attempt proof is `unproven predecessor`.
2. **Recovery.** Test process death at every cross-file handoff and old-version migration on copies of staging budgets. The current tests include restart, rejection, lost acknowledgement, disk write failures and page cuts. They do not exhaust all fault points or retention windows. Local request receipts are bounded to 64, reversal records to 100. An interrupted retry after a newer revision returns `ALREADY_COMMITTED`; the host needs to reload that newer view. No persistent app-wide retry journal was added for other service methods.
3. **Devices and rollout.** Run actual Windows and Linux desktop clients and physical Android, iPhone and iPad suspend and reconnect journeys against the same staging build. Verify a real mixed-device handoff, old offline clients, queue conservation and rollback. Before any production decision build from an immutable revision and rerun both CI workflows. Existing changes from other work were preserved. A working-tree digest cannot certify a signed release.

### Candidate identification

Base commit `fd2641fd7ecfae02b45efe0d5fdab423562b6200` had extensive local edits. Other host and runtime files were changing during the work. The following SHA-256 values identify the sampled files at verification time. Tool versions were Rust 1.99.0 on macOS, Node 24.14.1 and Xcode 27.1. The HTTP protocol is v2. Budget content schema and SQLite writer capability remain separate.

| Candidate | Files | SHA-256 |
| --- | --- | --- |
| Rust | 270 | `9479658dd5ed55d69b044eb679420bbcdac3e2fa4b2627d8c1150728c48c67bd` |
| Worker | 65 | `7e640c27b804bbb1b81a08771e9bc90c18d38004fe4575fef479a5bbe1e15325` |
| Hosts | 811 | `8273d9a7c5c54b9afa0e0082eea5d945382e78b252a6a1635a92bc4d6cb5adb5` |
| Rust QA client | 1 | `b57a3b95ae3cb4341765c4dc443afbc3866f1e623ee9cf38d01636d35fb597be` |
| QA APK | 1 | `74e703ecb0e982c6f32a5ec8fb3d6c2192e7bb8b87c3b4728780e1c09b2e717c` |
| Apple simulator library | 1 | `ad884c449d401f0341638057115765560aef67fe8176ddd3dc7f87388eec214d` |

Source digests use the sorted repository-relative paths. Each input line contains the file SHA-256, one space, the path and a newline. The Rust set covers the crate workspace manifests, lockfile, crate sources, tests and examples. The Worker set covers the local Wrangler config, migrations, TypeScript sources and sync v2 scripts. Hosts cover Swift app and test sources, Kotlin sources, desktop TypeScript and Tauri Rust sources. The three binaries are local QA artifacts. No release signing or remote upload was performed.
