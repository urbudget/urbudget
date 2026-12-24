# Stage 5 · Shared budget controls and local review

22 December 2026 · Local branch `codex/shared-budgets-unified` · Based on `7d32699e`

## What someone can do

Open **Account & sync → Shared budgets** on desktop, iPhone, iPad or Android. The section appears when the Worker advertises household support or the account already has a relationship to manage. A missing capability on an older Worker leaves the section hidden. The budget library displays the role on readable shared entries.

1. **Owner** — Sync a private budget, select it and confirm the upgrade warning. A budget still using the older snapshot format needs a saved change from an updated app and a successful sync first. Promotion gives no other account access.
2. **Invite** — Choose viewer or editor, enter the recipient’s sign-in address and confirm. Send the resulting one-time code directly to that person over a private channel. UrBudget sends no email. The code expires in seven days. If it was lost or sent to the wrong person, withdraw it and issue another.
3. **Join** — Sign in with that address, paste the code and review the sender and role. Declining requires no plan or setup. Accepting may ask you to set up or unlock sync, then return and accept again. The app can retain the code in memory during this step. If the screen was closed or the process restarted, paste the original code again. A claimed invitation does not unlock content. An owner’s unlocked device finishes admission during sync.
4. **Manage** — The owner can change a role, withdraw an invitation, remove someone or offer ownership. A recipient can leave, cancel a proposed transfer, or take ownership with an eligible plan and a device that can open the current envelope. The prior owner loses access after handover. Removal rotates the key through an owner device. An offline person can keep previously read data and will learn about the change on reconnect.

## Architectural review

| Question | Decision and evidence |
| --- | --- |
| Who decides what people can do? | The [Rust presentation model](../../../crates/urbudget-services/src/cloud/v2/sharing/panel.rs) builds localized rows and commands. All hosts return the selected UID, alias, acting grant and displayed roster revision. Rust rejects a changed account or stale confirmation before changing the owner record. The [Worker](../../../web/src/sync-v2/resources.ts) rechecks authorization and the roster in the write transaction. |
| Can a server listing add a reader? | Owner promotion checks the selected local head. The private invitation carries the pinned owner contact and secret. Rust compares the contact at preview and validates a recipient proof during maintenance. Only the grant goes to the invitation preview and claim endpoints. Editing a server roster alone still fails the existing admission tests. |
| What is visible outside the budget? | The Worker knows account addresses, intended recipient, roles and membership. Only an owner’s management query returns member and invitation addresses. Preview exposes the sender address to the intended account. Names come from the local budget catalog. A pending or hidden budget without a readable name uses a short identifier. The notification feed contains no invitation or address. |
| How are secrets handled? | The clients keep invitation text out of persistent page caches and send it only to Rust for preview, acceptance or decline. Copy is deliberate. Android marks the clipboard sensitive. Apple uses a local clipboard item with a five-minute lifetime. Desktop uses the system clipboard, whose history the app cannot control. The encrypted owner record holds the pending secret. |
| What happens on expiry, pause or deletion? | Claim, accept and key publication are separate gates. Acceptance rechecks sponsorship, transfer state and the admission switch. Decline and owner withdrawal remain available at the service. Reset or deletion retires targeted invitations. The tests exercise the wrong account arriving first, duplicate invitations, an expired code, paused acceptance, lost sponsorship, deletion and transfer cancellation. |
| How are offline edits protected? | Stage 5 uses the existing effects, receipt, invalidation and withdrawal paths. A stale write revision cannot replay a demoted editor’s old changes. Recovery copies stay on the original device. The upgrade fixture verifies that the tagged client’s offline edit and the updated app’s edit both arrive after upgrade. |

## Upgrade order

The [schema and release notes](../../../web/SYNC_V2.md) describe migrations through 0028. On an isolated copy, verify the populated 0026 data, migrate identities and receipts with 0027, then apply 0028. The latter retires unaddressed preview invitations. It preserves active members. Do not assume that an earlier experimental version of 0027 has the final schema.

The shipped December desktop 1.0.20, Android 1.0.11 and iOS 1.0.10 tags point to `6353eee2`. The updated app’s first save can convert an individual private budget before anyone shares it. Older devices then need an update for that budget. The later pre-sharing build `58125b25` already understands private effects and needs an update at promotion. Neither case calls for wiping a device or resetting sync. Retain the original app data and sign in with the same account.

The in-app warning cannot reach a device running an older release. Coordinate store availability and tell users to update all devices before the first save with the newer writer. Leave public invitations off until the release checks are complete. Pausing new admissions protects ongoing access and rotation. Rolling back to a writer that lacks the shared resource model is unsafe.

## Local verification

| Surface | Result |
| --- | --- |
| Worker and data | 544 tests passed. Nine delivery and state tests passed. The design replay covered the first 26 migrations. The populated Worker fixture then applied 0027 and 0028. |
| Protocol | 18 scenarios passed in each of three modes, with live delivery off, in shadow mode and live. These included the two older clients, stale confirmation, wrong account, setup and retry, role changes, handover, removal, recovery and private budget isolation. |
| Rust workspace | 2,221 tests passed and eight were ignored. |
| Desktop | Frontend build passed. 1,811 UI tests passed and one was skipped. The macOS Tauri suite passed 12 and ignored three. |
| Android | 913 unit tests passed. The debug build and one ARM64 emulator lifecycle test passed. The test exercised promotion, issuing and withdrawing an invitation, and locking through JNI. |
| iPhone and iPad | Each simulator ran 721 tests with two skipped and no failures. The new request test checks scope preservation and omission of unrelated invitation text. |
| Windows and Linux | The engine type-checked for x86-64 MSVC and x86-64 Linux. There was no Windows runtime or SDK for a full native test. After restarting Docker Desktop, 1,746 engine, service and transport tests passed and two were ignored in a network-disabled ARM64 Linux container. Native Windows and Linux desktop credentials, rendering and packaging are still unverified. |
| Localization | The shared catalog and native translations cover all 14 supported languages. |

To repeat the protocol checks, supply local `sync_qa` executables built with keyring support. Use the current tree for `SYNC_QA_LOCAL_BINARY`, the tagged build for `SYNC_QA_TAGGED`, and the later pre-sharing build for `SYNC_QA_RELEASED`. The harness creates synthetic accounts and a loopback Worker.

```sh
node web/scripts/sync-v2-instances.mjs --sharing --live-off
node web/scripts/sync-v2-instances.mjs --sharing --shadow
node web/scripts/sync-v2-instances.mjs --sharing --live
```

## Before Stage 6

Keep public sharing and rollout closed. Qualify installed desktop hosts, native credential storage, physical phones and tablets, widgets and shortcuts, and a real two-person exchange between different platforms. Simulator request tests and process-level protocol tests do not cover every UI gesture or network interruption. Repeat the [rendered latency measurements](stage-4.5-integration.md) on release hardware. A fresh device still lacks a previous trust watermark. A device’s live working files are not encrypted by the access gate. Independent review of invitation delivery, device trust, recovery, storage and operational rollback remains outstanding.
