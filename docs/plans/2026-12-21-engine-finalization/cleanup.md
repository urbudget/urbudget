# Sync cleanup and regression checks

Follow-up to [one sync writer and automatic legacy conversion](implementation.md).
These changes run in the shared client and its adapters. They require no new
server migration, feature flag or user decision. The release prerequisites in
the [deployment notes](../../../web/SYNC_V2.md#deployment-boundary) still apply.

## Five changes

1. **Skip unnecessary work on an idle wake.** [Catalog queries](../../../crates/urbudget-core/src/budgets.rs)
   can read one row or only remote IDs without opening the budgets.
   The [store](../../../crates/urbudget-core/src/sync_storage.rs) checks work
   flags, local revision and an indexed identity and version in a read-only
   transaction. A clean result can avoid loading the saved ledger for that
   pass. Identity changes, missing indexes, pending work and files flagged for
   upgrade take the normal path. The notification comparison still reads
   revision tokens for local files. Work still grows with library size.
2. **Leave financial results with the budget engine.** Both valid assignments
   survive. The budget calculation supplies the current and future balances
   displayed by the clients. Delivery does not recalculate a shortfall, store
   a warning or ask for approval. Automatic recovery backups remain available.
3. **Report the committed result once.** [One serialized operation](../../../crates/urbudget-services/src/cloud/sync.rs)
   runs through the final [changed-budget comparison](../../../crates/urbudget-services/src/cloud/notifications.rs).
   A broken catalog returns an error. One unreadable budget can be isolated
   while other downloads continue. A failure after a successful local write
   still identifies the changed budget.
4. **Finish stale deletions automatically.** The library screens no longer
   offer a sync review or resubmission command. Persisted cancellation markers
   from older clients are recognized internally. A newer edit cancels a stale
   delete for that incarnation. A genuinely accepted deletion stays in Trash.
   The historical merger and its choices compile only in test builds with
   the corresponding test support. Local protections for editing reconciled
   entries remain in effect.
5. **Keep the verified upload together.** The [publication](../../../crates/urbudget-core/src/ordered_edits.rs)
   owns one candidate and its private execution evidence. The encoder borrows
   it. Freezing transfers ownership and checks the durable parent and journal
   again. Independent replay and receipt validation remain in place. Desktop,
   Swift and Kotlin check [21 common edit replies](../../../shared/fixtures/edit-results.json),
   including malformed objects, wrong tokens and mixed patch/snapshot replies.

## Checks worth repeating

Use the [local build commands](implementation.md#reproduce-locally). These
scenarios use disposable accounts and separate local stores.

- The Rust idle probe test checks SQLite bytecode for full JSON extraction,
  verifies a second window's token is unchanged, and exercises pending edits,
  lost indexes, catch-up, blocking and prepared uploads across restart.
- The [live client test](../../../web/scripts/sync-v2-instances.mjs) checks
  that a fresh download appears in the returned report and saved status. It
  simulates an old version flag on an otherwise clean file. The first run
  reproduced a stuck flag. Requiring normal validation cleared it. The next
  idle wake returned no changed budget IDs. Two separate assignments left a
  40,000-unit February shortfall that disappeared after the balance changed.
- The same script without flags covers interrupted receipts, catalog lifecycle,
  a deletion racing a save, process recovery and a damaged local file.
  `--live-off` and `--shadow` exercise automatic HTTP repair.
- `node web/scripts/sync-v2-checks.mjs --only LEGACY-NINE` covers an
  interrupted conversion of seven active and two trashed encrypted budgets
  followed by a fresh join. This is a fixture. Production data is untouched.

## Validation

These runs overlap. Their counts should be read separately.

| Target | Result |
| --- | --- |
| macOS Rust workspace | 2,145 passed, eight optional timings ignored |
| Optimized atomic operations | 39 passed, including the four optional atomic timings |
| Linux ARM64 offline container | 1,432 passed, six optional timings ignored |
| Windows MSVC and Linux x86-64 | Rust core and test targets cross-checked, no runtime execution on those targets |
| Desktop | TypeScript passed, 1,792 tests passed, one optional timing skipped |
| macOS Tauri shell | Five passed |
| iPhone and iPad simulators | 691 passed and two optional performance tests skipped on each |
| Android | 880 unit tests and one native emulator sync test passed |
| Web Worker | TypeScript passed and 473 tests passed |
| Shared translations | 5,884 strings checked across 13 translated languages |

The local client suites passed 35 lifecycle and recovery scenarios, 15 live
scenarios, two legacy scenarios, ten account setup and recovery scenarios,
and the live-off and shadow repair checks. The separate edit suites passed
16 atomic, 14 ordered, 29 action, 25 structural, 21 execution and 28 decision
cases. All 28 decision cases also passed with notifications and the older
actions flag both disabled. The backup, publication pause, wire format, rebasing and nine-budget
conversion checks passed. No release was deployed or signed.
