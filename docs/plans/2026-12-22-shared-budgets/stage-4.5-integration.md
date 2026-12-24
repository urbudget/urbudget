# Stage 4.5 integration review

**Local integration on 22 December 2026.** This combines the Codex work through `a62f74b4` with the completed Opus work through `ca9532df`. It also fixes initialization of Android’s instrumentation test. Both source branches retain their original histories. Public invitations, release builds and rollout remain outside this change.

## Which protocol to use

Use the [combined protocol](architecture.md). The Worker, Rust service and all three app families now use one resource model. The former device-specific approval command and local-only personal archive have been superseded. Trust decisions and personal fields travel under the account key. Unsent recovery copies stay on the device.

For Stage 5, select a specific local budget and send its `budgetId` and `uid` to `sync_membership` with `action=promote`. After promotion, `invite` returns the invitation text. The owner must pass it privately. The recipient calls `accept` with the complete invitation. If the reply contains `needsSync`, set up or unlock sync and submit the same invitation again. A claim alone gives no access to content.

The preview implementations used different records. Use the Worker and clients together on a fresh local sharing fixture. The populated pre-sharing migration and the pre-sharing build at `58125b25` are covered. The [Stage 5 tests](stage-5.md) add the actual December release. Converting already-shared data from an unpublished preview was outside these tests. Do not apply the revised migration over an existing preview database without a separate conversion or restore plan.

## Review of the ten reported issues

| Issue | Evidence in the combined implementation |
| --- | --- |
| A server listing could cause an unsolicited share | Promotion checks the local head, UID, alias and grant. The owner’s encrypted record controls recipients. Separate checks cover a never-shared budget, a stranger added to an existing household, changed identities, expired invitations and reassigned grants. |
| Sharing erased the owner’s personal data | Owner and second owner device retain import history, bank links, assistant notes, matching identifiers and loan history. Guests receive the financial fields, with private import text and connector data filtered out. |
| Lost owner passphrase | Locked trash, confirmed reset and confirmed account deletion succeed. Missing or stale confirmation fails. A guest’s unrelated budget survives. |
| Pre-sharing clients stopped syncing | A client built from `58125b25` continues syncing private changes. The shared budget requires an upgrade. The upgraded device catches up and publishes its pending edit. |
| Unsent changes after removal | Removal while locked, restart and recovery produce a separate device-only copy. A missed demotion followed by promotion also isolates the previous edits. A committed save whose answer was lost is not duplicated. |
| Month notes | Month identity survives filtering and edits. Members see notes while import-only fields stay personal. |
| Stale windows and cached results | A lock, sign-out, credential loss or access change closes shared content. Tests cover warm search results, prepared registers, a private register prepared before promotion, guest exports and a desktop form open during closure. |
| Lost acknowledgment during promotion | Both clients resume after restart and can write another budget. A conflicting receipt version is rejected. |
| Guest onboarding | An invited account without a plan can claim, set up sync, accept, edit and catch up. Each client uses the Worker’s availability answer. |
| Repeated saves | The live scheduler caps fast-mode batching at 1.2 seconds and retains backoff. The large-budget checks below verify every timed row after the last save. |

## Local verification

| Surface | Result |
| --- | --- |
| Worker and schema | 541 tests passed across 22 suites. All nine delivery and state tests passed. The design check replayed 26 earlier migrations. Worker tests also exercise the sharing migration on a populated database. |
| Household protocol | 16 scenarios passed with live delivery disabled, 16 in shadow mode and 16 with live delivery. All three runs included a December client. |
| Rust workspace on macOS | 2,221 passed and eight ignored, including native bridge tests. |
| Desktop | Production frontend build succeeded. 1,809 UI tests passed and one was skipped. A payee suggestion test in Reimburse failed once, then passed in a full rerun without code changes. The macOS Tauri suite passed 12 tests and ignored three. |
| Android | Debug app and test builds succeeded. 912 unit tests and one lifecycle instrumentation test passed on an ARM64 emulator. |
| iPhone and iPad | Each simulator ran 718 tests successfully and skipped two. |
| Linux | In a network-disabled ARM64 container, 1,746 engine, service and transport tests passed and two were ignored. The engine also type-checked for x86-64 Linux. |
| Windows | The engine type-checked for x86-64 MSVC. The service cross-build stopped in a native dependency because Windows SDK headers were unavailable. There was no local Windows runtime. |

The first shadow run saw one transfer error during concurrent direct fixture writes. Isolating direct database fixtures from Worker traffic removed that source of contention. Transfer passed in all three reruns. The cause of that first error was not independently established.

## Repeated saves on 50,000 transactions

The harness used optimized first-party Rust packages with debug assertions, separate device processes, a loopback Worker and synthetic accounts. A writer added five transactions and cleared fifteen others. Readers used live notifications and automatic sync. The harness sampled the slowest reader’s revision every 20 ms and checked all final transaction states. Each p95 is the nearest rank across twenty edits. Commit timing starts at the sender’s HTTP response.

| Accounts | Peer devices | Local save | Commit response to last peer | Edit to last peer | Encrypted upload |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 1 | 157 ms | 451 ms | 1,286 ms | 369 B |
| 2 | 1 | 160 ms | 391 ms | 1,292 ms | 369 B |
| 3 | 2 | 162 ms | 451 ms | 1,290 ms | 369 B |
| 8 | 7 | 155 ms | 1,002 ms | 1,881 ms | 368 B |
| 8, isolated repeat | 7 | 155 ms | 780 ms | 1,654 ms | 369 B |

The one-account comparison used two devices on a private budget. All other measurements used one editor and every other member as a reader. In the first eight-account run, local builds and tests were also active. The observed p95 of 1,002 ms already exceeds the one-second display target before a screen redraw. With no concurrent test suites the repeat took 780 ms. Treat the timing gate as open until a release build is measured on real hardware.

## What remains before release

* Measure commit to visible redraw on installed release builds, including foreground stalls, missed wakeups, background execution and competing windows. The plan’s one-second p95 target concerns the rendered screen. Database timings alone cannot satisfy it.
* Verify Windows and Linux desktop hosts with native credential storage, and physical Apple and Android devices including widgets and shortcuts. Simulator tests and Rust process tests do not reproduce those environments.
* Complete an independent review of invitation delivery, recovery and device trust before enabling external access. A fresh device lacks a prior watermark for detecting an older valid trust record. A disconnected device learns about removal only after reconnecting. Local working databases are readable to someone with direct file access. Recovery needs the original device vault.
* Keep public sharing disabled until the invitation and verification screens exist and the release checks are complete. This review did not start Stage 5.

## Repeating the local checks

Build the `sync_qa` example with the keyring feature and a debug build that accepts loopback endpoints. Set `SYNC_QA_RELEASED` to the local test binary from `58125b25` for the compatibility cases. The sharing suite creates a local Worker and rejects externally supplied endpoints.

```sh
node web/scripts/sync-v2-instances.mjs --sharing --live-off
node web/scripts/sync-v2-instances.mjs --sharing --shadow
node web/scripts/sync-v2-instances.mjs --sharing --live
SYNC_QA_ONLY="timed saves" node web/scripts/sync-v2-instances.mjs --sharing --live --measure-shared --accounts 8 --sharing-size 50000 --samples 20
```
