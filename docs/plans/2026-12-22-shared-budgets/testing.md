# Before testing shared budgets

This checklist follows [Stage 6.9](stage-6.9.md). The [sync protocol](../../../web/SYNC_V2.md)
describes the current server, file and recovery behavior. Keep file conversion disabled
and use synthetic accounts on the local Worker. Sharing stays closed outside those fixtures.

## Start with upgrades

| Run | What must survive |
| --- | --- |
| Install a tagged app, edit offline, then update in place | The edit, the local budget identity and private history. Check a second budget during the rollout wait. Repeat with the December effects client. |
| Run an updated client with the released server, then migrate and switch the server | Confirm that the client explains why the edit is queued. Restart before the server switch. Verify delivery exactly once after the switch, with conversion off. |
| Alternate ordinary edits on a private schema 2 budget between released and updated clients | Compare edits and import history on both. Race saves, return after 100 days, and lose an acknowledgement during the last update. An already converted budget must leave other private budgets compatible. |
| Use a newer feature or create a new schema 3 budget with an older installation still registered | Preserve its schema and unsent work through restart. Confirm it syncs after the last update or explicit retirement. |
| Reinstall one client while another stays signed in | Remove the obsolete installation from the surviving device. Confirm that elapsed time alone never releases the hold and the remaining clients can upgrade after removal. |
| Kill the process during save, after server commit and before the receipt is saved | Reopen twice. Check that each accepted edit appears once, queued work remains and the next edit can sync. |
| Disconnect an editor, edit, then remove access | Exercise locked and unlocked devices. Recover pending work as a device-only copy. Confirm the original stops receiving updates. |
| Interrupt recovery while copying, then reset sync | A restart must leave either a usable copy or the source available for another attempt. Confirm the copy stays local. |
| Disable sockets, resume, then restore live delivery | Compare both registers, balances, account badges and outstanding edits. Check a second account and app backgrounding. |

Use a fresh copy of each starting profile. Record the source and destination builds, OS,
device, test account role and observed totals. Run on Windows, Linux, macOS, iPhone, iPad
and Android. Include a large ledger, low free storage and an interrupted network.
For the mobile checks use disposable simulators or emulators before real devices.
The [Android runner](../../../android/README.md) verifies counts with `--check-counts`.
The optional `DeliveredSmsUiTest` needs a seeded emulator inbox.

## Regression checks for the December 23 cleanup

* On desktop remove a one-month income change from either month in the pair.
  Check target changes and same-day transaction ordering with two system languages.
* Compare an unapproved transfer and a split transfer against both phone registers.
  Apply two assistant cards with a manual edit between them, then undo and redo all three.
* Compare widgets, Attention and assistant counts for hidden and Uncategorized categories
  and a future-dated import. Check opening balances and monthly targets with zero frequency.
* Check a budget without a grouping preference and one with grouping explicitly disabled.
  On iPhone, compare KWD brokerage cash with the report and type Arabic and comma-decimal loan rates.
* Apply Quick Assign after a preview, then repeat after changing the available amount.
  The stale preview must be refused. New history rows retain the result and operation ID
  without a copy of the preview. Existing rows keep their original IDs and content.

## Compatibility decisions

Keep the ordered migration chain through 0033 and budget schemas 3 and 4. Rehearse
both clean installation and incremental migration before release. The tagged snapshot
client and the December client are different upgrade sources. The
[workflow](../../../.github/workflows/sync-v2.yml) pins both revisions. See
[local commands](../../../web/SYNC_V2.md#ordered-edit-regression-tests) for replay.

The SQLite file protocol can still be 5. The ordered journal requires writer 14.
Opening a database with pending edits and no current journal fence stops without rewriting
the queue. Keep unsupported experimental files intact. Diagnostic entries are capped at
256 per budget. The limit does not apply to pending edits or recovery copies.

Keep the desktop backup preference import, protocol 1 migration, the historical merger
fixtures and the comparison tools during testing. Retire test suites only after matching
their unique cases to tests of the shipping implementation.

## Local checks on December 23

| Scope | Result |
| --- | --- |
| Rust workspace on macOS | 2,310 passed, 10 ignored |
| Local Worker | Type checking and 561 tests passed |
| Loopback sync | 40 sharing and recovery scenarios, 2 upgrade checks, 13 approval checks, 21 execution cases, 16 atomic cases, 29 action cases and 14 ordered cases passed |
| Desktop | Type checking and 37 targeted tests passed. A report test timed out once while other builds ran. The focused run passed with one worker. |
| Android | 931 unit tests passed. Debug and instrumentation APKs built for arm64. Seven runner tests passed and 121 strict tests were counted. |
| iPhone simulator | Four focused tests passed for cash, holdings, transfers and loan rates |

These checks used local services and development builds. Hosted workflows, signed upgrades,
Android instrumentation, physical devices and full cross-platform qualification remain open.

## Concurrent edits after the December 23 cleanup

The [local report](../../../reports/contention-20261223/README.md) covers repeated
three-device races, a sleeping writer, app upgrades and rollback with pending work,
and a lost reply after a near-limit upload. The updated platform checks include Android
lifecycle instrumentation and exchanges with the native iPhone and iPad simulators.
Windows coverage is limited to type-checking the core. The earlier endurance job uses
the pre-change build.

Run the [publication tests](../../../web/SYNC_V2.md#ordered-edit-regression-tests)
at both accelerated and four-second intervals. Check each device's queue during editing
as well as the final list of transaction IDs. The [turn policy](../../../web/SYNC_V2.md#concurrent-publication)
needs migration 0034 on the server. It leaves local budget formats and file conversion
settings unchanged.
