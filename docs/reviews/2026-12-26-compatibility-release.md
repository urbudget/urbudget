# UrBudget 1.1.1 compatibility review

The first release prepares readers for later formats while continuing to write
ordinary private budgets at schema 2. This rehearsal used local builds,
synthetic accounts, temporary databases and a loopback Worker. It did not
check the production server, submit packages or change release controls.

## Upgrade and recovery

The released desktop 1.0.20, Android 1.0.11 and iOS 1.0.10 tags share the
Rust engine at `6353eee2`. One released engine executable represented that
generation. The other participants were the compatibility build and a
separate feature writer. These are service-level tests with a database per
device. See [reproduction steps](../../web/SYNC_V2.md#mixed-app-versions).

| Scenario | Observed outcome |
| --- | --- |
| BRIDGE | Ordinary clearing, bank matching and reconciliation stayed on schema 2. A higher-format edit, replacement or sync attachment was refused. A standalone restore remained local. The previous binary refused a newer local journal, and restarting the compatible binary delivered the pending purchase once. |
| BRIDGE-UPGRADE | A purchase saved offline in the previous release survived an in-place upgrade and reached another older client once. |
| MIXED | Old and new devices exchanged private edits in both directions. A lost response and competing save survived the final device upgrade. |
| MIXED-LIFECYCLE | A budget survived trash, restart and restore. A refused subcategory edit left no pending work, and the next purchase synced. |
| MIXED-SAVINGS | A preview's savings change and ordinary edit stayed queued through restart and reached a capable peer once after a simulated policy change. |
| BUDGET-UPGRADE | With the later policy enabled only in the test Worker, an older device kept its offline change to the upgraded budget, exchanged edits on a second budget and merged its pending change after updating. Closing enrollment preserved the upgraded budget. |

Keep unbound preview files above the private format local on sign-in. For a
preview that already has unsent changes linked to an account, preserve the
original installation. This release cannot send richer data through a closed
server policy. Never use an older writer to repair the local journal.

## Platform checks

| Check | Result |
| --- | --- |
| Rust on macOS | 2,354 core and services tests passed, 10 ignored. Both mobile adapters passed all 10 tests. |
| Linux ARM64 | 1,880 library tests passed in an offline container, four ignored. |
| Desktop | Production web bundle built. 1,870 UI tests passed, one skipped. Five native Mac tests and six loopback updater transport tests passed. |
| Android | ARM64 preview built and 965 JVM tests passed. |
| iOS | 748 simulator tests passed, three skipped. The skipped cases cover two benchmarks and the household exchange fixture. |
| Web | Type check and 599 tests passed. |
| Shared resources | 13 script tests passed. All 6,021 entries agreed across 13 translations. |

The final additional sign-in guard was verified in the macOS Rust suite, the
Android build and the mixed-version tests. The iOS simulator and Linux suites
ran before that platform-independent change. No physical phones or graphical
Linux desktop were exercised in this pass.

## Before distribution

- Confirm the compatible server acknowledges individual private saves on both
  old and new clients with the release flags closed. Keep 1.1.0 on hold.
- Verify signed in-place updates with synthetic budgets on actual devices.
  Exercise the [two-version Windows Store flight](../../desktop/README.md#verifying-an-updater-change).
  The local UI tests simulated a missing, stalled or failing native offer,
  an offline restart and a withdrawn notice. Windows package eligibility,
  installation and restart still need a real Store flight.
- Follow the [release sequence](../../RELEASING.md#compatibility-release-111).
  Adoption data informs the later rollout. It does not prove every dormant
  device can open a newer budget.
