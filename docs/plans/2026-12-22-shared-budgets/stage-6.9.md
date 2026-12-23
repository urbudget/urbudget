# Stage 6.9 · Shared budget recovery and supported formats

Local development on `codex/shared-budgets-unified`, starting from `6f477e99`. File conversion stays disabled. The installed SQLite budget format stays at 5. This stage adds catalog metadata, two Worker migrations and a recovery read. It leaves sharing enrollment and production settings alone.

## When the shared budget stops opening

The active stream starts at a full encrypted checkpoint. Previously, a damaged replacement could leave a new owner device with no readable state. Once the replacement committed, cleanup could discard the only usable predecessor.

* [Migration 0032](../../../web/migrations/0032_shared_recovery.sql) pins the previous complete checkpoint and its dependent pages in the same transaction as the new checkpoint. It reuses the encrypted objects. Two superseded streams are retained for up to 30 days each, within one resource, owner, incarnation and key epoch. With a checkpoint at least every 32 versions, that adds at most 64 references per shared budget. A large budget can still cost two additional full checkpoint objects plus their trailing pages.
* The [Worker](../../../web/src/sync-v2/index.ts) exposes the archive only to the active owner. It checks the head, session and current access around object reads. Expiry applies on read. Scheduled cleanup drops expired references in batches. Rotation, ownership transfer, trash and deletion release references early. The ordinary reader and invited members cannot fetch the archive.
* The [recovery screen model](../../../crates/urbudget-services/src/cloud/v2/sharing/panel.rs) warns of possible loss for everyone. The apps return an opaque identifier for the offered source. The engine binds the choice to the head, incarnation, membership, encrypted range and local confirmed version. It checks them again when the owner confirms and before it prepares a new key. Old confirmations without a source cannot opt someone into archive recovery.
* The [reader](../../../crates/urbudget-services/src/cloud/v2/read.rs) reconstructs the newest state it can verify. A bad page invalidates its dependent suffix. An unreadable checkpoint can take the search into the previous encrypted stream. Local fallback uses the confirmed shared projection, excluding personal data, unsent work and drafts. A failed fetch stops recovery. An apparent app-version mismatch first directs the owner to update while the writer is present.
* Publication goes through the existing key rotation and immutable delivery slot. A restart resumes the approved request or resolves the frozen delivery and its receipt. The owner must choose again if the source changes before preparation. A successful restore can discard edits after the last readable version. It does not repair unavailable storage or make an unreadable version readable.

The archive starts with the first eligible replacement after the migration. It cannot recover objects already collected, a damaged first checkpoint with no other copy, or an earlier key epoch. Keep an independent backup. A device with a verified local copy is still useful.

## Device-only recovery through a reset

[Withdrawn edits](../../../crates/urbudget-services/src/cloud/v2/withdrawal.rs) still require the original account to be signed in and unlocked. A device vault keeps its independent per-copy key. On Linux without a keyring the encrypted copy instead needs the original account key. A reset on another device used to replace the unlock parameters for that key.

* The catalog records the original generation, salt, key check and encrypted recovery wrapper alongside the encrypted work. It never adds a plaintext passphrase, code or derived key. Existing compatible copies get these parameters before the known bootstrap is replaced. A subsequent reset cannot overwrite a different generation.
* Desktop asks for the earlier passphrase or code only when needed. Cancel, failure and account changes clear the entry. Desktop, Android and iOS warn about edits on other devices before reset. If both original credentials are gone, or the original bootstrap was already lost before upgrade, this change cannot recreate the key.
* A leased initialization job reserves a single device-only destination. Drafts are written before the budget save that signals completion. Startup repair keeps the sealed source after interruption before that save. After it, publishing the copy, retiring the source and deleting its unlock parameters share a catalog transaction. A repeated repair cannot consume it twice.

## Opus review and the upgrade boundary

The review's **Old formats that nobody ever had** section refers to cloud envelopes 5–9 and edit versions 1–5. Local release references checked included `desktop-v1.0.20`, `ios-v1.0.10`, `android-v1.0.11` and `6353eee2`.

| Data | Behavior |
| --- | --- |
| Existing budget files | Keep the installed file reader and writer. No file conversion or history trial. |
| Released sync snapshots | Keep protocol 1 migration and snapshot formats 1–4. Import pending differences as version 6 edits with explicit assignment guards. Empty differences create no conflict. |
| Current sync | Format 10 checkpoints and effects with version 6 local edits. Existing IDs, frozen receipts and independent result versions keep their meanings. |
| Unreleased writers | Remove the interpreters and activation flag. Stop on unsupported input. Refuse a staged preview request at commit without advancing the budget. Preserve committed receipts. Do not silently relabel a preview file or queue. |

[Migration 0033](../../../web/migrations/0033_effect_writers.sql) replaces active preview triggers. Earlier migrations remain intact. Before any future deployment, check that real service data contains no preview writers, apply outstanding migrations in sequence, update all Worker and cleanup instances, then qualify clients with admissions closed. Retain the resource-aware reader and database on rollback. A pause must preserve existing streams, object references, receipts and pending edits.

## Local review and handoff

The engine owns selection, recovery and publication. Desktop, iPhone, iPad and Android pass the engine's confirmation request back unchanged. The additional earlier-credential field is specific to desktop. The archive read uses the existing authenticated transport, object limits and version checks.

| Local check | Result |
| --- | --- |
| Rust workspace on macOS | 2,305 passed, 10 ignored. Includes restart before and after the copy save, credential recovery across resets, snapshot imports and retired edit rejection. |
| Worker | Type checking and 560 tests passed. Includes forced transaction abort during archive retention followed by a retry, expiry, owner-only reads and a staged preview write across upgrade. |
| Local Worker with synthetic clients | All 28 live sharing scenarios passed. Fresh owner recovery covers a damaged page and a damaged checkpoint across restart. The separate invited-editor recovery and legacy protocol migration runs also passed. |
| Desktop | Type checking, 1,840 UI tests with one skipped and 12 Tauri tests with three ignored. After the final password dialog changes, 23 targeted dialog and recovery tests passed. |
| Other targets | Windows and Linux core cross-checks, iOS and Android adapter cross-checks, Android debug assembly and unit test task, and the arm64 iOS simulator test build passed. All 13 translation catalogs passed the shared strings check. |

The next phase is qualification. Exercise real upgrades and process kills on every target, including a Linux machine without a keyring, real phone storage pressure, fresh installs, and locked devices returning after a remote reset. Rehearse an interruption between upload and receipt with cleanup running, check storage cost on large households, and verify rollout and rollback on isolated copies. No live account, production deployment, remote push or customer file conversion was part of this work.
