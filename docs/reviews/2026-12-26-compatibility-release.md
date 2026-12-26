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

## Original platform checks at c1ad4f1b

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

## Physical devices at c1ad4f1b

Isolated debug builds on a Mac, Samsung Fold and iPhone 16 Pro Max upgraded the
same local test profiles from the released tags. The three devices and a released
engine observer agreed on the content and ordering of all 50,011 transactions,
the $75,329.25 balance, and zero queued uploads. This included offline saves,
process termination, three lost commit responses and a local Worker restart.
Two automatic purchases from the Fold reached the Mac balance about 7.0 and 20.5
seconds after server acceptance. One activity resume timed out while the Fold
was locked and passed on the unlocked repeat. These results predate the UI
integration. They do not qualify the new UI or retail upgrade packages.

## Local Savings & Deposits integration

The [scope review](../plans/2026-12-26-compatibility-and-features.md) compared
the three released tags, the held 1.1.0 changes and the 1.1.1 build switches.
The 77-file Plan Ahead snapshot was already included at `b101ef09`. The newer
Savings & Deposits changes were uncommitted on top of `ec776eb5`. The local
integration used a snapshot of all 112 changed and new files and retained the
newer app versions, identity checks and compatibility restrictions.

The report now uses the same minimum schema decision as the engine. A compatible
budget can report balance and movement without offering uncommittable editors
or claiming that unmeasured interest is zero. The same rule applies to CSV,
assistant reports, spreadsheets and proposals. Existing schema 5 files keep the
full account pages. No server switches or persisted formats changed in this pass.

| Local check | Result |
| --- | --- |
| Core and services with compatibility enabled | 2,360 passed and 10 ignored, including integration suites. The first attempt could not bind local mock servers. All passed on rerun with loopback access. |
| Desktop | Production web build passed, 1,873 UI tests passed and one skipped. |
| Android | 997 JVM tests passed. Preview and instrumented test Kotlin sources compiled. Debug lint reported 0 errors, 916 warnings and 6 hints across the app. Native packaging and device instrumentation were outside this pass. |
| iOS | 764 simulator tests passed and three skipped. |
| Resources | 6,119 entries agreed across all 13 translations. The iOS compiler catalog check found all 3,796 entries in use and translated. All 13 catalog and version script tests passed. |
| After the assistant policy change | Reran the core, services and both mobile adapter library suites. 1,898 passed and four were ignored. All six mixed-version cases passed again on the final engine, including preview recovery with a simulated policy change. |

The library rerun overlaps the larger Rust pass. Do not add the counts.
The desktop and iOS UI suites were repeated after the assistant change. On one
desktop run the CD test clicked a disabled menu while refreshed numbers were
pending. It now waits for the control to be enabled. The full suite and four
additional runs of the deposit tests passed. Android lint identified a stale
budget identity read. The account and report screens now use the register's
observed access state. An open form retains its draft and disables submission
if access becomes view only. The iOS coverage check also identified four
unused strings, now removed with obsolete Android resources.

Existing preview data, retail users and live systems were untouched.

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
