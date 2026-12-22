# Automatic sync after the engine review

[Original cases and timing](README.md) · [Adding an edit](../../../RUST-ENGINE.md#adding-an-edit-to-the-shared-engine) · [Storage and wire protocols](../../../../web/SYNC_V2.md)

The Worker orders saves, stores receipts and signals clients. A signal prompts a client to read the accepted state. The sender's Rust engine evaluates pending operations on the accepted parent. Only the resolved writes or a checkpoint go to the effects reader. The user never has to reconcile sync conflicts. Two independent purchases still count twice. The last accepted write wins when two devices explicitly set the same scalar.

[Subsequent implementation, migration and validation](../implementation.md)

## What changed

| Failure | Shared rule | Regression examples |
| --- | --- | --- |
| Duplicate, replaced or moved bank feeds | A link names both endpoints. Changes to provider-specific settings and removal require the observed relationship. Changing the assignment owns the feed as well as its affected account rows. An old Undo cannot reclaim a feed by writing a different account. | `bank-link`, `relink`, `flip-feed`, `bank-moved`, `bank-undo` |
| Invalid transfer after independent endpoint edits | A proposed route must work with the other endpoint on the accepted parent. An invalid group leaves that route alone. The memo can still apply. | `route-false`, `route-true` |
| Stale writes and deletes after ID reuse | A deliberate re-entry after a deletion has a new lifetime. Independent imports of an initial occurrence share the first lifetime. | `new-generation`, `replaced-amount`, `replaced-delete`, `duplicate-bank` |
| Incoming transfers skipped in mixed selections | The writer names the selected eligible posting legs and observed generations even if their statuses already match. Reconciled legs stay protected. | `register-card`, `register-checking`, `repeat-leg`, `split-leg` |
| Undo loses its guard as receipts rotate | Keep evidence for the undo and redo stacks in addition to the rolling receipt window. A missing proof on a linked budget cannot make the caller's inverse authoritative. | `reachable-1`, `reachable-99`, `reachable-100`, `published-redo` |
| Undo erases movement history | Capture the movements actually appended in each month. Published reversals append compensating movements. An unpublished tail can still be withdrawn. | `reverse-replacement`, `multi-month-replacement` |
| Settings overwrite siblings or form an invalid pair | Name each selected colour. Validate grouping and decimal marks together. Preserve the independent symbol. Explicit empty lists carry a write without discarding concurrent insertions. | `flag-create`, `flag-clear`, `flag-equal`, `separator`, `explicit_empty_and_absent_lists_survive_delivery` |
| A retry after an intervening edit asks for a reload | An identical request at a later revision gets the current snapshot. Desktop, Apple and Android install it before considering a patch. A mismatched request fingerprint remains an error. | `replay-newer` and bridge tests |
| A malformed page lets Undo overwrite an unowned change | The sender records secondary writes and checks mechanical replay against its result. The reader checks coverage before accepting the page. | `receiver_requires_ownership_for_a_changed_field` |
| One ledger copy per selected memo | The recorder indexes the ledger once and isolates supported scalar groups to one posting. Unknown combinations keep full recording. Forward effects and the inverse share the captured patch. | `bulk_cost` |

## Compatibility

The SQLite writer capability advances to 14. Private journal version 6 retains the observed identities needed during re-execution. The effects envelope stays at 10. Old pending actions retain their original interpretation and publish a checkpoint when an effects delta would require more ownership information. Old writers must respect the local writer fence. A release rollback needs a build that understands the upgraded files.

## Verification

All checks used local builds and synthetic data. No production rollout or server configuration change was made.

| Checks | Result |
| --- | --- |
| [Decision cases](../../../../web/scripts/sync-v2-decisions.mjs) on three clients and a local Worker | 27 passed in each of four modes, 108 passes. Effects and compatibility paths each ran with notifications on and off. |
| Other local sync suites | 105 passed across atomic edits, ordering, actions, structural changes and execution. All 15 WebSocket scenarios passed. |
| [Worker protocol](../../../../web/scripts/sync-v2-protocol.mjs) | Local migration, replay, write fences, restore, interrupted upload and reset passed. TypeScript and 470 web tests passed. |
| macOS ARM64 Rust workspace | 2,134 passed, 7 timing tests ignored by default. |
| [Optimized atomic operations](../../../../crates/urbudget-core/tests/atomic_operations.rs) and [ordered storage](../../../../crates/urbudget-core/tests/ordered_storage.rs) | 35 and 23 passed, including the three normally ignored atomic benchmarks and the writer 12 and 13 downgrade checks. These overlap the workspace tests. |
| Linux ARM64 | 1,426 passed, 5 ignored across the core library and four integration suites in an offline container. |
| Windows MSVC and Linux GNU x86-64 | Core and test targets type-checked. Desktop applications were not run on these systems. |
| macOS desktop | Desktop type check, 1,789 UI tests and 5 Tauri tests passed. One UI test skipped. |
| iPhone and iPad | 690 passed and 2 skipped on each simulator. |
| Android | 877 unit tests and the isolated emulator reconnect test passed. |

The final storage fixture cleanup switched test-only connections to the actual writer registration. The optimized atomic and storage suites ran again with that helper. The workspace and Linux totals above precede the fixture cleanup.

### Bulk measurements

The original optimized Mac sample took 3,665 ms to resolve and verify one 4,000-row memo save. Three final warm samples took 119.6, 120.4 and 116.8 ms. The median was about 120 ms, with all 4,000 independent groups present. Local edit time in those samples was 148–155 ms. A run during other builds measured 303 ms for resolution and 360 ms for the local edit. The samples exclude network and encryption. These measurements do not establish phone latency or memory usage. High-fanout changes can still require full recording.

### Reproduction and release limits

Follow [the reproduction commands](README.md#reproduce-from-the-repository-root). The Worker cases now run in [CI](../../../../.github/workflows/sync-v2.yml). The Rust wrapper runs the maintained integration tests directly.

Before production, qualify upgrades with pending edits, recovery and rollback using signed builds and staging data. Exercise interrupted cross-platform handoff, physical-device backgrounding, and large budgets on a low-memory phone. The local tests cannot establish those outcomes.
