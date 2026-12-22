# Field-level sync verification

20 December 2026 · [Original review](2026-12-20-field-level-sync-review.md) · [Sync policy](../../web/SYNC_V2.md#automatic-merge-policy)

**Keep live notifications and fast saves disabled for release.** The seven reported failures passed their local regression checks. The full Rust and desktop suites still have failures, and released client builds need a compatibility run. No production configuration or data changed.

## What changed

The [change writer](../../crates/urbudget-core/src/sync_changes.rs) and [merger](../../crates/urbudget-core/src/sync_merge.rs) share the keys for collections and split lines. The receiver compares against its common version and verifies the field description against the encrypted checkpoint. This works when an intervening publication was missed. The server still receives a full encrypted checkpoint. Individual edits determine which values survive a merge.

| Finding | Result verified |
| --- | --- |
| 1. Account moves and split edits | An amount correction keeps a balanced set of amounts. The account change and identifiable line edits survive in either publication order. New split IDs are assigned when saving and survive undo, redo and restart. Tests include a reorder and editing a surviving line during insertion or removal. |
| 2. Reconciliation | Changing category preserves reconciliation. A concurrent amount change invalidates a new reconciliation for the previous amount. Status stays with its account leg. |
| 3. Split transfer amount | A new bank claim follows the amount on its matched leg. A corrected amount drops the invalid claim and its inferred clearing. The original credit is available to import after restart. |
| 4. Competing transfer claims | The last publication owns the bank row. Both transfers and independent evidence on other legs remain. After restarting the writer, the next purchase reaches the other devices. |
| 5. Future plans | A target is keyed by category and effective month. Income is keyed by effective month. Edits in other months survive additions and removals, including deletion of the final row. |
| 6. Bank texts | Import history merges by source message ID. The third client recognizes all four source IDs individually after restart. Explicit removals are respected. |
| 7. Older writers | An incompatible app stops before merging a protected update. The old local copy and queued edits remain intact. Opening the same data folder with the updated build lets sync complete automatically. Both publication orders preserve the corrected amounts and clearing. |

The [line and bank rules](../../crates/urbudget-core/src/sync_merge/edits.rs) avoid guessing which indistinguishable legacy split was edited. Ambiguous layouts and inseparable financial changes keep a coherent posting. Independent transactions remain separate. Competing changes to the same value follow server acceptance order. No conflict review step was added.

## Evidence

- The [Rust regression suite](../../crates/urbudget-core/tests/sync_changes.rs) covers field assignment, removal, null, no-op, membership, nested changes, reordered rows, stale or absent descriptions, bank evidence and history. All 19 tests passed. The full workspace passed 1,964 tests before a concurrent bank import migration. The latest full run passed 1,959 with five failures and five ignored. Four failures concern CSV columns, currency, unsupported dates and OFX/QIF handling. The fifth concerns obsolete translations. The six bank and transfer races passed on the current statement reader.
- All 16 review replays passed using three separate native clients, local SQLite and a local Worker with D1 and R2. The nine delivery runs passed 80 checks across live, disabled, shadow, legacy and both batching speeds, including 900 independent edits and a 50,000-transaction budget. The Worker passed 466 tests, the protocol check and ten device approval and recovery scenarios.
- Thirteen selected compatibility and recovery scenarios passed. The [permanent three-client test](../../web/scripts/sync-v2-checks.mjs) checks both publication orders, queue state, account balances, category activity, bank previews, future plans and text deduplication. The [desktop CI matrix](../../.github/workflows/sync-v2.yml) is configured to run the 19 field tests and `FIELD-MERGE` on Windows, Linux and macOS.
- On macOS, 108 focused desktop tests and six Tauri tests passed. The production TypeScript check and Vite build passed. The latest broader run recorded 134 failures in 29 files while the desktop editing and read APIs were changing. The [bank import dialog](../../desktop/src/BankSync.tsx) now advances only after a successful save and uses the committed budget as its baseline. Its failing test and an additional disk failure regression passed on the focused rerun. The full TypeScript check still reported 17 errors in tests, including callers of the retired `api.action`. Other UI failures in planning, loans and reports need independent triage.
- Both iPhone and iPad simulators ran 721 tests each with two skipped and zero failures. Android passed 909 JVM tests, both debug APK builds and the emulator lifecycle test with a queued bank text. The three-client races ran through the shared native service on macOS.

## Before release

Run `FIELD-UPGRADE` with each supported pre-field binary using the [local verification commands](../../web/SYNC_V2.md#local-verification). The local comparison used a frozen pre-change build. Published applications remain unverified. Encrypted envelope format 3 applies to protected updates on both protocols even when sockets are disabled. A device running an incompatible build needs an app update before it can resume that budget. Resolve the remaining statement, localization and desktop failures, run the Windows and Linux jobs and verify background behavior on physical devices. These checks used synthetic data throughout.
