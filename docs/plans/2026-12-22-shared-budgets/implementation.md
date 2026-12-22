# Shared budgets, stages 2–4

Local implementation based on the combined tree at `58a3a0c7`. Production, hosted workflows and real accounts were untouched. This document tracks implementation and validation against the [architecture review](README.md) and [delivery plan](stage-4.md). Public invitation controls and phased launch belong to later stages.

The [combined Stage 4.5 review](stage-4.5-integration.md) and [protocol rules](architecture.md) supersede the [first Stage 4.5 pass](stage-4.5.md). The results below describe the original stages 2–4 build.

## What happens on a save

Rust records the user's changes with their edit IDs. An unlocked writer encrypts the resolved effects for the budget. One Worker transaction decides whether this installation can publish against this version and commits the new head, receipts and recipient positions. Each socket can wake its own account. The same HTTP path reads authoritative state after a wake, a restart or a missed hint. No user has to choose a winning edit or reconcile a sync operation.

A grant belongs to one membership. A role change can invalidate a pending write even if no money changed. Leaving and returning creates a fresh grant. A budget key changes at a membership checkpoint. The proof key remains with the author. A receipt for a write made before removal can be acknowledged without disclosing the current budget.

## Implementation and evidence

| Step | Implementation | Local evidence and limits |
| --- | --- | --- |
| 1. Access contract | Owner sponsors reads and edits. Eight accounts including the owner. Editors author, viewers receive. | Worker tests exercise roles, eight recipients, a ninth refusal, unpaid guests and subscription expiry. |
| 2. Resource identity | [Migration 0027](../../../web/migrations/0027_shared_resources.sql) makes the stable UID the parent of memberships, keys and receipts. The existing ordered head keeps its unique owner and storage address. | Migrated synthetic fixtures with seven active heads and two in Trash, checking UID, state, proof and foreign keys. No production conversion. |
| 3. Acceptance | Per-edit positions point to the installation's accepted operation. Proofs are independent of the current budget key. Shared replies omit the head. | Lost response, removal, exact retry, stale role and recipient overflow rollback. |
| 4. Authorization | [Worker policy](../../../web/src/sync-v2/resources.ts) checks membership, write revision, roster, epoch, expected version and sponsor in the commit. Reads check access again after object fetch. | Tests include removal during fetch, transfer to a new sponsor, expired sponsorship, reset and old writers. |
| 5. Key distribution | [Shared Rust code](../../../crates/urbudget-services/src/cloud/v2/sharing.rs) uses the hpke library in authenticated mode. The existing unlock key seals the account bundle. Each recipient gets a wrap bound to the resource, epoch, sender and recipient keys, account and grant. | Rust tests reject substituted grants and sender keys. The directory is trusted. Independent key and recovery review is outstanding. |
| 6. Promotion and privacy | Promotion reads an accepted server prefix, projects ledger content and issues a new checkpoint. The same projection applies on later publications. A private snapshot is sealed locally when filtering is necessary. | Sentinel and nested-field tests, plus the three-client conversion. Multi-group or private changes can require a checkpoint. The private archive has no user-facing recovery flow. |
| 7. Membership and lifecycle | Internal `sync_resources` and `sync_membership` calls cover promotion, expiring invitations, acceptance, removal, leave, roles, transfer offer and consent. Key maintenance runs on an eligible unlocked device. | New grants after rejoin, expired invitations, consent, missing guest wraps and automatic rotation. Reset and deletion protect promoted owners. Expired Trash uses the same recipient machinery. |
| 8. Local permissions | Rust separates authoring from remote application and checks persistent access on local files. Backup, full export, recovery, lifecycle and connection creation have separate permissions. | Two SQLite connections, cached access, lock, restart, recovery and viewer denials. Revoked files are fenced. This does not securely erase all previously decrypted copies. |
| 9. Delivery | The transaction captures affected accounts before and after a change. [Dispatch](../../../web/src/sync-v2/live.ts) coalesces by recipient and epoch after commit. | Independent recipient positions, rollback on recipient failure and loopback live delivery. Lost hints rely on the normal repair path. |
| 10. Recovery | Catalog observations, withdrawals, key holds and cursor persist together. The file access fence is installed first. Receipt probing precedes retry. A missing guest wrap holds only that alias and schedules owner maintenance. | Restart across an interrupted access change, retry without a new event, dropped commit reply, removal and rejoin. Full process-kill matrix remains open. |
| 11. Hosts | Rust emits access changes separately from financial revisions. Desktop, iOS and Android invalidate displayed data on permission changes even at the same revision. | Host unit tests and simulator checks. Complete multi-window, widget, shortcut and background process qualification remains open. |
| 12. Validation and controls | [Three-client driver](../../../web/scripts/sync-v2-instances.mjs), [Worker regression tests](../../../web/test/shared.test.ts) and local changes to the existing OS validation workflow. | Local results below. Hosted jobs, signed devices, staging rollback and independent review are pending. |

## Running the checks

From the repository root with dependencies installed, use a local environment without a remote QA URL. The household driver refuses an external endpoint.

```sh
npm --prefix web run check
cargo test --locked --workspace --manifest-path crates/Cargo.toml --no-fail-fast
cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa --features keyring
node web/scripts/sync-v2-protocol.mjs
node web/scripts/sync-v2-instances.mjs --sharing --live-off
node web/scripts/sync-v2-instances.mjs --sharing --shadow
node web/scripts/sync-v2-instances.mjs --sharing --live
node web/scripts/sync-v2-instances.mjs --sharing --live --sharing-size 50000
node docs/plans/2026-12-22-shared-budgets/review.mjs
node --test docs/plans/2026-12-22-shared-budgets/delivery.test.mjs web/scripts/sync-v2-state.test.mjs
```

The review probe intentionally reproduces the historical schema through 0026 and its own in-memory model. The Worker suite exercises 0027. The household test uses three independent Rust processes on macOS and local workerd storage. Setup and fault scenarios drive explicit repair passes. The timed live edit uses the automatic wait loop with no manual sync during timing.

| Local run | Passed | Ignored or skipped |
| --- | ---: | ---: |
| Final Rust workspace, including integration tests and both native Rust bridges | 2,201 | 8 |
| Final Worker typecheck and tests | 532 | 0 |
| Delivery model and diagnostic privacy | 9 | 0 |
| Desktop build and UI tests | 1,808 | 1 |
| Tauri tests on macOS | 12 | 3 |
| Android debug unit tests and arm64 debug assembly | 912 | 0 |
| iPhone 18 Pro simulator | 718 | 2 |
| iPad A16 simulator | 718 | 2 |

The platform builds and host tests preceded the final Rust permission and key-hold changes. The full Rust suite and all three independent-client delivery modes were rerun after those changes. The local Worker migration and fault test also passed. No Windows or Linux runtime was used.

### Scale sample

One debug run per size after avoiding an unnecessary full ledger copy. The timer includes a CLI budget read, JSON serialization, saving, the sender delay and polling full budgets on the recipients. These figures measure observation by the test driver. They cannot establish rendered release-build p95.

| Existing transactions | Start to commit response | Response to both readers | Total | Encrypted edit |
| ---: | ---: | ---: | ---: | ---: |
| 1,000 | 592 ms | 69 ms | 661 ms | 343 B |
| 10,000 | 1,236 ms | 495 ms | 1,731 ms | 341 B |
| 50,000 | 4,296 ms | 2,457 ms | 6,754 ms | 344 B |

In the first 50,000-row run the readers completed their content requests within 154 ms of the commit response. The end-to-end observation took 6,865 ms. Profile save, apply and rendering separately on release builds before changing network behavior. The largest sample exceeds both time targets numerically.

## Release boundary

Keep sharing and real-time launch disabled pending qualification. `SYNC_SHARING_ENABLED` controls new keys and initial promotion. `SYNC_ADMISSIONS_ENABLED` gates invitations and activation. A pause must still allow removals and maintenance of existing relationships. `SYNC_LIVE_ENABLED`, `SYNC_LIVE_SHADOW` and `SYNC_FAST_SAVES` control delivery and pacing separately. `SYNC_V2_PUBLICATION_PAUSED` pauses publication. Turning flags off does not undo a schema migration or decrypt a promoted resource.

Before rollout, rehearse migration and rollback with retained data in isolated staging. Test signed builds, multi-process races, platform caches, backups, widgets and intents, loss of an owner key, every interruption boundary, transfer under quota pressure, and the eight-account load profile. Review the projection against real connector and import formats and verify private archive recovery. Review the trusted directory and key lifecycle independently. Revocation takes effect at the server immediately and reaches a disconnected device on subsequent contact. Previously read copies cannot be recalled.
