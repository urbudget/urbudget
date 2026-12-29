# Sync v2 server

The Worker serves the protocol under `/api/v2/sync`. `src/sync-v2/protocol.ts`
defines the wire types and validation. All counters are canonical decimal strings.
All routes accept an authenticated native bearer session. The HTTP sync routes also
accept protected web sessions. The live upgrade requires the native bearer session. A subscription is required at commit for
create, update, restore and conversion. Reads, receipts, cancellation,
deletion and recovery of already stored content remain available without it.

## Deployment boundary

First deploy the [retention bridge](#encrypted-file-recovery) on the released
Worker and drain old deletion jobs. Then apply migrations [0022](migrations/0022_sync_actions.sql),
[0023](migrations/0023_sync_edit_receipts.sql), [0024](migrations/0024_sync_effects.sql),
[0025](migrations/0025_legacy_conversion.sql), [0026](migrations/0026_budget_identity.sql),
[0027](migrations/0027_shared_resources.sql), [0028](migrations/0028_invitation_recipient.sql),
[0029](migrations/0029_invitation_lookup.sql), [0030](migrations/0030_updated_devices.sql), [0031](migrations/0031_sharing_lifetime.sql),
[0032](migrations/0032_shared_recovery.sql), [0033](migrations/0033_effect_writers.sql),
[0034](migrations/0034_sync_update_turns.sql), [0035](migrations/0035_sync_recovery_files.sql),
[0036](migrations/0036_sync_snapshot_reads.sql),
[0037](migrations/0037_sync_upgrade_reservations.sql),
[0038](migrations/0038_sync_device_reports.sql)
and [0039](migrations/0039_sync_rollout.sql)
in order before deploying this Worker. Apply only migrations that are outstanding.
Migration 0026 assigns one resource ID to every existing head, including retained
trash. Its insert trigger covers older Workers and legacy imports during rollout.
Check that every head has exactly one identity before switching Workers.
Migration 0027 carries forward the stable budget IDs and existing ordered receipt positions.
Migration 0028 invalidates unaddressed preview invitations. Owners must reissue those invitations
to the intended email. Active grants survive. A database with an earlier experimental variant
of 0027 requires its own migration assessment before reuse. Verify on an isolated copy first.
Migration 0029 indexes the exact recipient and expiry lookup. Addressed invitations survive.
Migration 0031 removes abandoned invitation cells and obsolete receipts. It retains a
per-account, per-budget version floor when personal records are removed. The floor holds
only a number and follows account and budget deletion. Updated guests attach a second
proof covering when they answered. The Worker checks expiry at acceptance and allows
five minutes of clock skew for the dated proof. An offline owner can honor a timely,
verified answer later. Without that proof, the previous expiration rule applies.
Rehearse the migration on an isolated copy before opening admissions.
Migration 0032 retains references to superseded encrypted shared checkpoints.
Migration 0033 updates the active stream and receipt triggers.
Migration 0034 adds an empty table for short-lived publication turns. Older Workers
ignore it. Leave it in place during a rollback. No client database, upload journal,
encrypted payload or enrollment setting changes with this migration. Keep the prior
migration files for upgrades. Install the schema before starting a new Worker
and update every object cleanup worker before opening sharing.
Migration 0035 imports the bridge's outstanding deletion queue and adds recovery
holds in the same transaction that replaces each reference. It requires no client update.
Migration 0036 starts an empty, bounded index of recently superseded private
snapshots. It can coexist with the retention-aware Worker during a rollback.
Keep the schema in place. Only the new Worker serves the indexed versions.
Migration 0037 records reservations for the first incompatible edit on a budget.
Migration 0038 adds three nullable fields to the installation table. Apply it
before deploying the Worker that advertises `deviceReports: 1`. Leave the columns
in place on Worker rollback. Older clients can still register and sync. New clients
skip completion reports when bootstrap lacks the flag.
Migration 0039 adds build and key scoped confirmation, invalidation triggers and
the optional rollout observation table. Old timestamps do not qualify a device for
first sharing. Leave these additions in place across a Worker rollback. Protect
receipts and outstanding reservations. See the [1.2.0 operator plan](../docs/plans/1.2.0-rollout/operations.md#required-server-work)
for eligibility, pilot configuration and rollback, and [Admin monitoring](../docs/plans/1.2.0-rollout/README.md#read-the-rollout-in-admin)
for measurement limits. No legacy budget content needs to be decrypted for these schema changes.

Both production modes require an explicit `SYNC_EFFECTS_PERCENT`, a registered
writer and private support on every active installation with access. Background
conversion also requires `SYNC_LEGACY_CONVERSION_ENABLED=1` in `updated` mode.
Existing scoped reservations can finish after withdrawal.
`SYNC_EFFECTS_ENABLED` decides which budgets may move to format 10. This change is
one-way per budget. Older clients can keep working on other budgets.

| Value | What moves |
| --- | --- |
| `budget` | On a private create or update, allow the app to switch only a budget whose content or existing schema requires a newer reader. Other private saves stay compatible. |
| `updated` | Allow the first format 10 save once every active installation with access has advertised support. |
| `1` | Force eligibility for loopback development fixtures with login codes only. |
| `0` | Block new approvals and unreserved conversions. Existing format 10 streams continue to sync. Ordinary compatible snapshots can still be saved. |

In `budget` mode the Worker advertises `budgetUpgrades: 1` to eligible accounts on capable clients.
It leaves `effects` and `convertLegacy` false. Clients that predate this signal
continue sending compatible snapshots and keep incompatible changes queued.
The sending app decides what the encrypted content requires. Prepare and commit
both check the registered writer, the rollout mode and the expected parent.
Only a full checkpoint can change the format. An older reader can still see
the budget in the catalog and gets `UPDATE_REQUIRED` when requesting its content.
On update the device can merge its pending edits against the current version.

The first edit that would change a synced budget's availability shows a warning
in the edit review. The preview key includes the impact, so a change from
older-device restrictions to a complete pause requires a new decision. An
ordinary edit or a change to a device-only budget requires no sync confirmation.
The frozen 1.2.0 feature writer and compatibility builds both create
ordinary budgets at schema 2. Newer content can raise the schema.

Each installation identifies its capability with `X-Sync-Resources: 1`. Migration 0030
starts existing registrations as unconfirmed. A device that has been offline for months
can hold unsent edits. Neither its last contact time nor the name of another device
proves an update. A user can remove a stale installation from the device list. A
retired installation or one cut off by a key reset no longer holds up conversion.
Removing an installation does not sign it out or erase its data.

An ordinary app update keeps the installation ID, key and delivery sequence.
On registration and unlocked catalog requests, reporting clients send
`X-Sync-Platform` (android, ios, linux, macos or windows) and `X-Sync-Version`
(three numeric components). A change refreshes the existing row immediately.
Neither field grants capabilities. An older client may supply neither, and a
missing version alone is never a reason to retire a device. Removal is explicit
and cannot interrupt an upload already staged on the server. A disconnected
device may still have local edits. When it returns and writes, the existing
retired-installation recovery path resolves the old receipt and uses a fresh ID.

In either mode a returning older installation holds up new approvals. It needs
an update for budgets that already switched. Other budgets keep syncing.
Switching off enrollment preserves existing streams. Live delivery and sharing
are independent. The private support bit alone cannot unlock first sharing.
Owner devices require the qualified build and confirmation from the same
installation, profile and key scope. Joining members need matching evidence too,
with a narrow [empty guest exception](../docs/plans/1.2.0-rollout/operations.md#decisions-under-retries-and-device-changes).
Existing grants, removal and subsequent key maintenance remain available.

Run `node scripts/sync-v2-checks.mjs --only MIXED,MIXED-LIFECYCLE,BUDGET-UPGRADE,MIXED-SAVINGS,PAUSE --old <released-sync-qa>`
from `web` after building the current sync QA binary. The tests use a local Worker
and synthetic accounts. They cover a previously queued change, a lost reply, an
offline writer, a second compatible budget, a changed warning and rollback.

### Local sharing and upgrades

Keep sharing disabled for rollout. The native account page reads `sync.household` from
`/me`. Missing means hidden. Existing members and owners retain management when admissions
are paused. A guest can claim an addressed invitation without personal sync, then set up or
unlock sync and accept again. A claim never supplies a content key.

The [local Stage 6 harness](../docs/plans/2026-12-22-shared-budgets/stage-6.md) enables
sharing and admissions with a 100% cohort only on its isolated loopback Worker.
For local upgrade tests the default is `updated`. The mixed-client tests age a registered reader by years and verify two-way
sync continues through a competing save and interrupted delivery. Downgrade fixtures
separately simulate an installation that had already advertised the new capability.
Set `SYNC_QA_PROMOTED=1` only for a separate rehearsal of unconditional activation
on a local Worker. Leave it unset for mixed-version checks.
Production configuration stays unchanged.

| Control | Effect |
| --- | --- |
| `SYNC_SHARING_ENABLED=1` and `SYNC_SHARING_PERCENT` | Select sponsoring accounts deterministically, independently of live delivery. Use whole percentages 0 through 100. Missing or invalid percentages keep enrollment closed. Check eligibility at first promotion and commit and on new invitations. Previously promoted heads retain their keys and grants. |
| `SYNC_ADMISSIONS_ENABLED=1` | Allow new invitations, claims, acceptance and first delivery of a member key. An already issued invitation may still be used after the sponsoring cohort shrinks if admissions stay open. An addressed invitation by itself gives neither a subscription nor read access. |
| `SYNC_SHARED_WRITES_PAUSED=1` | Hold ordinary shared updates including at the final commit. Resolve frozen requests by receipt, preserve unpublished edits, and continue private saves, authorized reads, withdrawals and maintenance. This narrow switch permits owner key checkpoints and lifecycle operations. |
| `SYNC_FAST_SAVES`, `SYNC_LIVE_ENABLED` | Change live hints first, then save pacing within that group. Keep authoritative HTTP catch-up available. |

To stop new households, close admissions and set the sponsoring percentage to zero.
An unfinished first promotion waits for re-enrollment. For a shared publication incident
also pause shared writes. Keep the resource-aware Worker and tables. A device that missed
the pause may have an accepted receipt. Resolve that request before replaying any work.
Never restore an older writer over the new schema or drop membership tables as a rollback.
The global publication pause affects private sync and key checkpoints too.

Test the shipped snapshot reader separately from the later effects reader. The first needs
an update after conversion of an individual private budget. The second can read private
effects but needs an update for a promoted budget. Keep both devices' local files and
pending journals during upgrades. Resume with the same account and sync key.

The [release Worker](src/index.ts) retires the protocol 1 HTTP API. All methods
under `/api/v1/sync` return 426 `sync_upgrade_required` before any session,
billing or storage work. The older [test writer](test/legacy-worker.ts) only
seeds historical fixtures. See the [cutover checks](../docs/plans/1.2.0-rollout/operations.md#retire-protocol-1-with-the-compatible-server).
This retirement preserves the existing v2 initial setup state, data recovery,
receipt replay and legacy ciphertext support.

`SYNC_IMPORT_PERCENT` controls only the v2 migration or reset of a legacy key.
It defaults to zero for rollout. It cannot reactivate protocol 1.
With `SYNC_V2_ENABLED="1"`, a new account uses
`keySetup`. An unmigrated account can import its existing key and ledger via
`migrateProtocol` using a verified saved key or its passphrase. An explicit
forgotten-passphrase reset goes through one v2 `keyReset` control bound to
the original protocol, key generation and catalog epoch. Registration can
supply a missing epoch only while the identity and key remain unchanged.
Disabling activation blocks first setup and import. Existing v2 accounts
retain access.

### Converting legacy ciphertext automatically

A v2 account can still have `legacy-v1` payloads. On the next authorized,
unlocked sync, after user edits and lifecycle work, [Rust](../crates/urbudget-services/src/cloud/v2/conversion.rs)
checks the catalog for these objects, including retained trash. The device
authenticates each original, validates it and reopens the encrypted format-10
checkpoint to compare the complete budget, including unknown properties.
The Worker never sees plaintext. No budget needs to be opened in the UI.

`convertLegacy` uses the same frozen bytes, sequence and receipt as other
uploads. The Worker checks the source generation, epoch, incarnation, version,
format and eligibility at prepare and commit. A concurrent winner invalidates
the stale conversion. A lost response replays the receipt. The replacement
preserves identity, device, ancestry, trash state, deletion time and expiry.
It increments the version once and creates no user edit or Undo entry.
A locked device, paused publication, missing entitlement or disabled enrollment
leaves the source for a later eligible sync. Failed authentication or validation
leaves the original in place.

Migration 0025 retains a reference to the original encrypted object for up to
14 days, capped by any earlier trash expiry. Purge, a new incarnation, key
reset and account deletion end that reference. Maintenance removes expired
references and normal object cleanup retires unreferenced objects. This copy
never appears in the catalog. Monitor aggregate counts by state and payload
format, plus unexpired backup counts. An offline account may remain pending.

The deploy workflow first applies every migration to a disposable local database,
after TypeScript and Worker tests pass, before its remote migration step.

The Worker checks both old and current references during cleanup. D1 triggers fence old
budget writes and key resets after cutover, including requests already past an
old Worker's middleware. Another trigger prevents an old Worker's ambiguous
upload cleanup from receiving an adopted object key via `INSERT ... RETURNING`.
Migration preserves existing key material, versions, and immutable ciphertext;
legacy payload descriptors retain their original budget-only AAD context.

Each head the move seeds records its origin, `legacy: {incarnation, revision}` (migration
`0016_sync_v2_legacy_origin.sql`): the incarnation the move gave it and the v1 revision it
carried. Nothing writes it again. A device that was on v1 links its copy of a budget, by the
budget's id and its own v1 ledger and base, while the head keeps that incarnation, however often
other devices have rewritten the head since. It links at the revision it last synced, and its next
pass merges what it missed against that base. A restore gives the head a new incarnation, and a
copy that can't be linked (restored since, or the device's ledger is gone) stays on the device
beside the account's budget, its row saying so on every pass. Heads moved before 0016 existed got
their origin from 0016 itself when they still had the move's incarnation (32 lowercase hex
digits, which no app makes), with their version then standing in for the revision.

After activation, rollback must retain this compatible schema/protocol. Set
`SYNC_V2_ENABLED=0` to stop further activations. Set
`SYNC_V2_PUBLICATION_PAUSED=1` to pause new content, conversions and key controls;
the server returns retryable 503 without consuming their delivery slot. Read,
receipt replay, cancellation, trash, and purge continue. Existing staged leases
can expire normally with a terminal receipt. Remove the pause to resume. Never
drop tombstones/receipts, reopen legacy writes, or rewind D1 independently of R2.

## Recovering a damaged shared checkpoint

An active owner can see the available range in `/sharing/resources?manage=1`.
The content route takes the current head version, incarnation, the earlier
version in `at` and `recovery=1`. The normal history endpoint still stops at
the current checkpoint. Recovery reads require current owner access and
the same budget, incarnation and key epoch. Superseding a checkpoint pins
its complete encrypted stream in the same transaction. The two most
recent predecessor streams expire individually 30 days after replacement.
Trash, key rotation, handoff or deletion ends that access earlier.

An owner must confirm restoration. The engine tries the latest verified
state first, discards dependent changes after a damaged page, and republishes
what it verified under a fresh key. Later edits can be lost. A missing object
or transport error stops the operation. Retry the same delivery after an
interruption. See [Stage 6.9](../docs/plans/2026-12-22-shared-budgets/stage-6.9.md)
for the local fallback, reset behavior and release checks.

## Concurrent publication

After a version conflict, [the Worker](src/sync-v2/turns.ts) gives the oldest waiting
writer the next opportunity to prepare an ordinary update to that ordered budget.
The losing request gets a terminal conflict receipt and a turn in the same database
transaction. Other writers can keep editing locally and use the existing retry path.
A successful commit consumes its turn alongside the receipt. A request that already
prepared still passes all the normal checks at commit, including the parent version.

The Worker checks the budget identity, incarnation, roster, key epoch, device and
current editing grant again when choosing a turn. An expired or ineligible turn
stops counting immediately, even if maintenance has yet to delete it. A turn lasts
six seconds, allowing for four-second batches on clients with fast saves disabled
and two seconds for the next read and prepare. A new attempt that catches up to a newer parent can refresh that
interval. Duplicate delivery and repeated attempts at the same version cannot.
A client that goes to sleep or takes longer between retries can lose its place.
After an update conflict the native coordinator schedules a fallback pass in
half a second. A live notification or an explicit sync can run sooner. Restart
reconstructs pending work from the durable queue without needing a timer or turn.
Legacy writes, changes to access or keys, trash, restore and reset bypass this queue.

## What each encrypted update contains

The shared [publication policy](../crates/urbudget-services/src/cloud/v2/publish.rs)
selects one representation for a given budget and confirmed version.
An eligible first format 10 save always sends a full checkpoint. Existing effects
streams continue without downgrade. When enrollment is closed or an installation
is waiting to update, a private budget can use the released format 2 checkpoint if
the server advertises `snapshotEdits: 1`, `editProofs: 1` and `editReceipts: 1`.
The encrypted budget must still be schema 2, including the minimum schema required
by its content. A save that needs a newer schema stays local until promotion is
possible. The same rules apply to creates and restores. No fields are stripped
to make a save appear compatible. Shared resources always require effects.

A small delta can skip
checkpoint compression if the serialized recovery image fits a conservative
bound. Otherwise the encoder checks its compressed size. Individual deltas
are capped at 256 KiB, limiting a new stream to under 8 MiB of trailing deltas.

The [effect codec](../crates/urbudget-core/src/ordered_edits/effects.rs)
serializes a save ID and ordered groups. A group carries the sparse resulting
fields, structural changes, ownership paths and any supersession reason.
Equal sets still carry ownership. Only the sender stores predecessor values
and reversal plans. The receiver checks the authenticated parent, applies the
resolved writes and validates the budget before advancing the cursor.
The sender verifies this mechanical replay before sealing. A complete
checkpoint anchors conversion, rotation and large updates where the delta
would cost more. A promoted stream cannot revert to an earlier writer.

All platforms share the [SQLite journal](../crates/urbudget-core/src/ordered_edits.rs)
and [action interpreter](../crates/urbudget-core/src/ordered_edits/actions.rs).
The [native writer](../crates/urbudget-core/src/ordered_edits/actions/writer.rs)
records sets, removals, keyed inserts, deletes and order changes from the resolved
command. Direct replacements use the same writer. Applying the action must
reproduce the candidate before SQLite can commit. Memo, payee text and status edits verify
the complete affected posting when eligible for the single-row path. The inverse stays local. A save
with several steps has one ID and one Undo boundary. A failed step rolls back
the entire save. The Rust service takes a contiguous prefix of that queue,
checks that applying it to the confirmed budget reproduces the saved revision,
then freezes one immutable encrypted request for the entire prefix.

For independent transaction inserts, the Rust engine indexes existing IDs once per
replay and executes each insert against its referenced accounts, categories and
schema floor. It verifies the exact appended rows before installing them. A reused
ID, deletion marker, bank claim, missing definition or deferred work sends the
operation through the full ledger rules. Structural writes invalidate the index.
The local saved result binds the action and the dependency fingerprint together.
Earlier clients treat the `append-1:` fingerprint as a cache miss and replay the
same version 6 action. Newer clients verify older fingerprints against the full
parent. The edit, its inverse and its saved result still commit together.

A **save** owns one journal ID, one receipt and one local inverse. Each
**operation** in it has a stable ordinal. The first operation uses the
original fields and `then` holds the rest in order. The engine evaluates
each operation against the result of the previous one. A stale dependency
can supersede that operation without cancelling a different command in
the same save. A move keeps both legs together. A published Undo checks
the guards of every operation against the same parent before writing
anything. Independent fields can be reversed separately. A **page** groups complete
saves for delivery. Changing page boundaries cannot change their effects.

The [transport crate](../crates/urbudget-sync-transport/src/lib.rs) handles
authenticated requests, payload descriptors, page reads, delivery and
installation receipts. It has no dependency on the budget engine. The
[reader](../crates/urbudget-services/src/cloud/v2/read.rs) decrypts the
verified suffix and calls the shared engine. WebSocket events only wake
this reader. Reconnects and periodic catch-up use the same path.

For example, clearing an existing purchase writes the following transaction
fields. The action also carries its ID, format and the affected leg's account
and generation. It carries no memo, amount, payee or calculated balance.

```json
{"transactions":{"t":{"status":{"set":"cleared"}}}}
```

The authenticated `context.writer` identifies the encrypted payload.

| Writer | Content | Publication rule |
| --- | --- | --- |
| Absent | Snapshot formats 1 through 4 | Released clients and upgrade inputs. |
| `effects-1` | Format 10, accepted writes in save and group order | Append only to an existing effects stream with its exact parent. |
| `effects-base-1` | Format 10, complete state and confirmed owners | Create, conversion, rotation, restore or large update. |

Each accepted page advances the budget version by one. The sender orders
the actions within that page. D1 checks the expected parent during prepare
and checks again inside the commit transaction. If a peer wins the race,
the sender reads that version and reapplies its remaining original actions
in order. It retries automatically with a fresh request identity. An old
receipt beyond the cursor still triggers the historical gap reader.
Format 10 deltas require an authenticated parent of exactly `version - 1`.

The service uses the existing prepare, blob and commit routes. D1 writes
the head, catalog event and installation receipt in one transaction.
[Migration 0022](migrations/0022_sync_actions.sql) retains prior objects
while they are needed and preserves accepted page receipts through checkpoint
rotation. A retry of the same installation sequence and digest returns its
receipt. Reusing a committed page ID with different content is rejected.

[Migration 0023](migrations/0023_sync_edit_receipts.sql) records each edit
in the same transaction. A Worker advertising `editReceipts: 1` accepts
`editIds` in the signed-in client's manifest. An action update must identify
between 1 and 512 edits, in order. More saves wait for the next page.
When the Worker advertises `editProofs: 1`, the sender also provides one
opaque tag per edit. It uses HMAC-SHA256 with the budget encryption key
and a domain-separated canonical encoding of the budget, incarnation and
original action. For a new reversal, the proof binds its ID and target ID. Its provisional inverse may change during re-execution. A new request or checkpoint can change the page digest
while keeping every edit proof unchanged. The manifest digest binds IDs,
proofs and ciphertext. D1 stores the proofs inside the page receipt.
Field names, values, financial evidence and writer history remain encrypted.

The Rust sender resolves a journal prefix into one immutable publication.
The encoder borrows its budget, writer history and optional page. The store
moves the verified budget into the durable request after checking the local
token, binding and journal in the freeze transaction. A retry reuses the
stored bytes. The receiver still independently verifies the resulting writes.

Each successful response includes `edits` with an ID and zero-based ordinal
per edit. Its exact position is the pair of budget version and ordinal
inside the incarnation. The client verifies every ID and ordinal against
the frozen journal before acknowledging any part of the request. Another
operation reusing a single accepted ID is rejected in full. To look up an
individual receipt use `GET /budgets/:id/edits/:edit?incarnation=I` with
the current account scope. It returns the ID, version, ordinal, operation ID
and digest. The installation receipt and this lookup survive compaction.

A device returning with a restored outbox uses `POST /budgets/:id/receipts`
with its installation scope and a JSON body containing `incarnation`,
`through` and up to 512 `ids`. The response covers only that incarnation
and versions at or before the verified parent. The client checks each
proof against its original edit and removes confirmed IDs before replay.
Pending purchases on the same file remain eligible. A missing proof on a
historical duplicate, a mismatched proof or an unknown format preserves
the journal and stops the publication. An absent ID is still pending.

`GET /budgets/:id/content?version=N&incarnation=I` returns the head. Add
`&at=V` to fetch one earlier page in that chain. The client walks back to
its verified cursor or the nearest checkpoint, then applies pages in
ascending order. A changed head during a read causes a retry. A missing or
unsupported page cannot advance the applied cursor. WebSocket hints only
wake the same HTTP loop used on resume and reconnect.

The first update based on a positive multiple of 32 requests a new checkpoint.
An exact version check protects ordinary appends that race this write.
Checkpoint replacement releases older ciphertext references. Receipts remain
for the life of the incarnation. The latest head plus referenced history
counts toward the account size limit.

### Mixed app versions

A compatible checkpoint uses the existing private v2 account key and envelope
without a writer marker. Updated readers can also use the encrypted writer guards.
A released client may omit those guards when it next saves. The existing checkpoint
comparison then reconstructs the guards needed by pending conditional edits.
An ordinary edit can replace an imported `legacy-v1` head already in the v2 catalog.
This never resumes protocol 1 writes or background conversion.

A server from before migration 0022 cannot record individual receipts. Applying
SQL alone leaves its API unchanged. A current app can receive compatible content
on that server, but queues outgoing saves until a compatible Worker is running.
Deploy and verify that Worker before distributing the apps.

The 1.1.1 compatibility apps start new private budgets at schema 2. Ordinary
saves, bank matches and reconciliations preserve that floor. Edits and backup
replacements requiring a higher floor fail before changing the existing file.
A newer backup restored as a new budget stays on the device. The app can
read and edit an already upgraded budget without lowering its format. A
previous preview's frozen requests and unsent richer edits survive restart.
With enrollment closed a pending upgrade must wait. The later feature client
starts new budgets at schema 3 and can raise the floor on an existing budget.

To reproduce locally, build two copies from the repository root and supply
a released `sync_qa` executable as `OLD_CLIENT`. The harness uses isolated
SQLite files, synthetic accounts and a loopback Worker. The feature client
and temporary budget policy are only for the later upgrade rehearsal.

```sh
qa=$(mktemp -d)
cargo build --offline --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa --features test-support
cp crates/target/debug/examples/sync_qa "$qa/feature"
cargo build --offline --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa --features test-support,compatibility-release
(cd web && WRANGLER_SEND_METRICS=false node scripts/sync-v2-checks.mjs --old "${OLD_CLIENT:?absolute path to released sync_qa}" --feature-client "$qa/feature" --only BRIDGE,BRIDGE-UPGRADE,MIXED,MIXED-SAVINGS,MIXED-LIFECYCLE,BUDGET-UPGRADE)
```

An older device with its own database can continue exchanging compatible
edits. Reinstalling an older binary over the updated device can hit the local
journal writer fence. Verify refusal, restart the capable app, then check
that the unsent transaction reached the peer exactly once.

An update uses the same ordered journal, prefix limit, individual proofs,
parent version, local freeze and receipt checks as effects. The server chooses
one winning parent. If an older installation registers between prepare and commit,
a rejected conversion keeps edits pending for a new attempt. A committed request
whose response was lost keeps its original bytes even if eligibility changes.
Replay the receipt before choosing the next representation. Never publish a second
version of an unacknowledged edit. After promotion, the Worker refuses older writes.
Trash and purge carry a capability marker for the
current stream and no encrypted content. Keep readers for offline journals,
older checkpoints, backups and immutable requests until they have a verified
upgrade path. A rollback build must still read all promoted streams and files.

The SQLite writer capability is 14. Existing floor 12 and 13 journals remain
migration inputs. The first journal append or receipt
of a converted budget installs the writer guards. A dirty pre-journal
file imports its pending changes once from its verified ancestor.
A missing queue on an upgraded, acknowledged file with unexplained
changes is an integrity error. Protocol 1 is migration-only in this client.

Cloud envelopes 5 through 9 and local edits 1 through 5 existed only in
development. The current edit version is 6. The importer records older
snapshot changes as current edits, including the original funding guards.
The engine preserves observed transaction lifetimes, feed assignments,
selected posting legs and movement compensation. A reader stops on an
unsupported version and keeps the local queue. An unsupported request
already staged at upgrade receives a terminal rejection on commit. A
previously committed request still returns its immutable receipt.

The engine applies each save locally before commit and again at its
position in the server order. An existing transaction ID keeps its row.
Re-entry after deletion must have observed that deletion. An earlier
catch-up cannot rewind a schedule. Replacing a category consumes the
source once and moves its current assignments, references and history.
A change to transfer structure owns the dependent endpoints and lines.
A manual source status keeps its account and generation guard. A sparse
transaction form explicitly targeting a scalar such as a memo can advance
the local revision and acquire ownership even if its value already matches.
An empty form creates no journal entry.

Publication uses `Store::resolve_upload`. The freeze transaction rechecks
the binding, exact queued actions and candidate before persisting the private
execution alongside the upload. Promoted catch-up uses `Store::install_page`.
Legacy readers retain `Store::execute_page`. The engine
returns the budget and writer checkpoint together. A failed operation
cannot publish ownership for the prefix that preceded it. The journal
keeps local execution groups, transaction flags and deleted transaction
IDs outside the published action. SQLite indexes pending deletions and
re-creations. A write looks up the affected IDs and replays pending work
only for a relevant lifetime change or a row without the index metadata.
Independent imports of the same initial occurrence share one identity.
Re-creating a deleted transaction starts a new lifetime. An edit targeting
the old lifetime cannot modify or delete its replacement. A replay is still required to check history
when the file has unacknowledged edits.

A local request receipt belongs to one command fingerprint. At the same
revision a retry can replay the saved patch. After another save, the reply
includes the current snapshot, an empty patch and `replayed: true`. Hosts
install that snapshot without issuing a new command. Undo and Redo protect
the revisions still reachable from the session history. With no proof for
a linked revision, the engine suppresses the reversal.

The [implementation and verification notes](../docs/plans/2026-12-21-sync-architecture-audit/follow-up/execution.md)
include the offline benchmark and model tests.

An enrolled recovery draft at version 3 retains the resolved save ID and
operations alongside the patch. Restore verifies the budget identity,
revision and replayed result before commit. Version 2 drafts have only
an absolute patch. Compatibility checkpoints carry the encrypted writer
map even when live notifications are disabled.

Run the [decision regressions](scripts/sync-v2-decisions.mjs) with
`node web/scripts/sync-v2-checks.mjs --structural --decisions` from the repo
root. Run these and the [structural regression tests](scripts/sync-v2-structural.mjs) using
the [four local configurations](../docs/plans/2026-12-21-sync-architecture-audit/follow-up/implementation.md).

Old checkpoints without
writer IDs cannot prove that a value changed away and back. For a legacy
snapshot, the client retains the version that changed a guarded field
while conditional work is pending. A full effects checkpoint anchors this
state when converting. Full ownership tracking requires writer-aware clients. Ship the receipt-capable Worker before enabling new conversions.
An older reader must preserve its local edits on an unsupported format.

## Diagnosing a local budget

Run `node web/scripts/sync-v2-state.mjs /path/to/budget.sqlite3` on a local
test file or consistent copy. Append an opaque edit ID to look up a
specific pending or retained save. The read-only tool reports queue counts,
revision numbers, opaque queued edit IDs, conditional writes and delivery
state. The last ten local receipt outcomes include the version, ordinal,
operation count, distinct written target count, reason and any writer IDs
blocking Undo. Each operation shows its ordinal, kind, written target count
and available writer IDs. An outcome of `awaiting gap` carries
`provisional: true` because the sender recorded it before reading the
missing versions. Catch-up advances the cursor without rewriting that
trace. Check `fetchThrough` for a current gap. The command omits
financial values, record identifiers, paths, keys, payloads and drafts.
On device, `sync_edit_log` links original paths to their observed writers
before and after each acknowledged save. The local trace records the
accepted paths and skip reason per operation. It may contain a copy of the
original input. All diagnostic entries age out after 256 edits, including
rejected edits. Pending edits, recovery copies and notices have separate
lifetimes. When a save or part of it was set
aside, the device that made it also stores one sentence naming what it
changed as a notice on the budget (`ordered_edits::acknowledged`), shown until
the person dismisses it. An Undo of something changed since, and an entry or
deletion another device already made, store none. Treat this database as sensitive budget data.

| Observation | What it means |
| --- | --- |
| `frozenThrough` has a value | A request already has a durable identity. Resolve the original receipt before sending another request. |
| `fetchThrough` exceeds `appliedThrough` | The server accepted this device's page after other edits. The sender still needs those versions. |
| `queued` is positive | Local actions still need to be applied to the server order. |
| `JOURNAL_MISSING` | An upgraded dirty file lacks its original IDs. Preserve a consistent copy and investigate the journal. |
| `ACTION_MISMATCH` | The recorded actions did not reproduce the stored collection at the reported revision. The journal is retained. |
| `SYNC_GAP` | The proposed cursor was earlier than a known receipt. The client must download the missing pages. |

## Automatic sync policy

An upload freezes a prefix ending at the captured local revision. A retry
with an unknown outcome uses the same request and receipt identity.
Acceptance retires only that prefix. The binding advances once all preceding pages are accounted for. A rejection
keeps the original instructions. A receive writes the checkpoint and
projected budget together, without authoring edits from the projection.
This matters when a bank claim is provisionally displaced and a third
device corrects the competing transaction before commit.

Undo of an isolated unfrozen tail withdraws the original. A rejected
attempt can also be withdrawn when the verified receipt lookup covers
the unchanged tail and proves neither save was accepted. Redo of a
withdrawn move reissues the original relative decision with a fresh ID.

After handoff, Undo references the target save. A frozen private execution
becomes eligible only on its matching receipt. A target on the same page
is resolved at its actual position. A target separated by a page cut pins
its accepted evidence into the suffix. A restored queue whose target
committed elsewhere cannot substitute guessed predecessor values.
[Property ownership](../crates/urbudget-core/src/ordered_edits/actions/owners.rs)
is checked before any part of a conditional edit runs. Overlapping groups
share their guard outcome. Later writes, including a change away and back,
protect their groups. Only a proven chain of local reversals can restore
eligibility. Diagnostic retention has no role in Undo eligibility.

The four service methods for ordinary edits, Undo, Redo and recovery
accept a caller-stable `requestId`. A retry of a keyed write consults the
local receipt before validating the original token. A different request
under that ID is refused. If the budget has advanced, `ALREADY_COMMITTED`
indicates a refresh is required. Recent local receipts are bounded to 64
entries and scoped to this file. They are separate from cloud edit receipts.

An outstanding receipt beyond a gap keeps optimistic ownership separate
from the confirmed cursor until catch-up. Checkpoints carry confirmed
ownership. Older dirty files import once from the saved ancestor. Old
journal rows without IDs receive stable IDs in the opening transaction.

Independent edits combine. For a collision on the same value, the last
change accepted by the server wins. The app saves a verified recovery
copy before displacing competing server data. A failed backup stops
publication and leaves the edits available for retry. Clean catch-up
does not back up every revision. A format upgrade reuses a verified copy
when its revision and content still match.

A direct assignment and a confirmed Quick Assign plan set specific cells.
A move from the budget screen or an accepted assistant proposal records
a signed source and destination together and applies its
amount to the current balances. Separate equal moves have different IDs.
A missing target supersedes the whole command. A category or account
removal checks references in the proposed final state. Removing the last
required split supersedes that structural operation. An independent memo still applies.
The publication service makes none of these budget decisions.
Independent single-line amount edits
recompute the total. A competing redistribution stays balanced as a unit. An ordinary purchase can move accounts independently.
Classification follows identifiable lines through amount changes and reorders,
including surviving keyed lines when another line is added or removed.
New purchases in linked budgets get durable line identities at commit. A scheduled
occurrence keeps its template identities. Older lines without IDs require
an unambiguous match. A register clear belongs to its account leg
and generation. Moving away and back creates a different leg.
Reconciliation follows an unchanged account, date and amount through a
classification edit. A field edit cannot bring back a deleted purchase.
Recreating the purchase requires an explicit operation.
If a new reimbursement races the removal of
its purchase, sync preserves the purchase and the reimbursement together.
A later deliberate removal does not recreate the purchase from an old link.
If a corrected purchase instead becomes an inflow, a newly linked,
categorized deposit keeps its amount and category and loses the invalid
link. A competing classification of an existing deposit can supersede
a new reimbursement link.
Competing payment categories for the same card are reconciled before
merging assignments and movement history, so funding follows the surviving
category. Independent postings on both devices remain in the ledger.
If the combined budget still fails validation, automatic sync preserves the
saved local work and the server version and retries without publishing a
replacement budget or asking the user to choose. Authentication, schema
checks, account boundaries and local draft protection still apply.

Each independently confirmed transaction, reconciliation adjustment or
deposit counts. Matching dates and amounts alone never collapse transfers.
Exact record identities and unambiguous bank claims still deduplicate.
Opposite bank matches on one transfer retain both account keys. Two existing
purchases or transfers newly matched to the same bank row survive separately.
The last published claim owns the row. Losing the claim removes its inferred
clearing while preserving independent evidence on other legs. A correction
that invalidates a winning claim reactivates the latest eligible displaced
claim. If none remains, the bank row becomes available on the next import.
The encrypted budget retains this evidence across checkpoints.
For a split transfer the test uses the amount on the matched account leg.
Two cash-limited approvals may leave a shortfall. Keep both assignments.
The Rust budget calculation supplies `readyToAssign` and `futureShortfalls`
to every budget screen, including on a first download. Sync neither diagnoses
that plan nor asks the user to approve it again.

A whole-budget deletion applies only to the version the person deleted.
If another device saved a newer version first, sync cancels the stale
deletion and keeps the newer budget active. A subsequent intentional delete
uses the version then on screen. Accepted tombstones still fence old writes.
Older clients may have persisted a `deletion_conflict` job. The next
authorized pass resumes the cancellation for that incarnation automatically.
It never turns a stale delete into a new delete or restores accepted trash.

If the device was uploading when Trash was requested, the library captures
the prepared operation and digest alongside the confirmed version. Completing
that verified receipt can advance the deletion by one direct successor in the
same transaction that completes delivery. A gap, a rebase containing incoming
work, a different identity, or an unrelated receipt cannot advance the deletion.
The original version comparison still applies when the delete reaches the server.

A [restore request](../crates/urbudget-core/src/budgets.rs) records the
account, remote budget, key generation, catalog epoch, incarnation, version
and deletion time in the same transaction that queues the request.
The deletion time survives legacy conversion. A later deletion after a
restore has a different incarnation and supersedes the old request. An
older queued restore with no identifiable target cannot reactivate trash.
A restore requested while a local deletion is pending refers to that
operation. An unsent deletion can be cancelled locally. If the server
accepted it, only its verified receipt can identify the trash to restore.

An intentionally removed download follows a restore in the catalog alone
when no local file or pending operation exists. It stays removed until
the person opens it. Existing files still require verified ancestry.

A refused Remove download leaves no job. Retirement under the file's write
lock is the acceptance point. Startup can finish a committed removal and drops
an abandoned journal when the file shows retirement never committed.

A device preference change shares the sync operation lock. While sync is
disabled, the client can follow lifecycle metadata, retire stale deletions
and check a lost receipt. It does not prepare or retry content uploads,
restore retained content, or start legacy conversions. If the receipt is
still unknown, the existing delivery slot waits for re-enablement. A device
without an active subscription retains read access when sync is enabled.
The final send checks the selected account and its current key, including for
previously encrypted retries. A locked client can settle an existing receipt
and follow lifecycle metadata. It holds uncommitted content until unlock.

## What a sync pass reads

The coordinator holds one operation lock through the before/after revision
checks and publishes one report, including changed budget IDs if a later
step fails. A catalog error is reported explicitly. An unreadable individual
file does not turn the rest of the library into an empty list.

The catalog supplies identities, lifecycle state and paths. A read-only
[per-file check](../crates/urbudget-core/src/sync_storage.rs) reads local
work flags and a SQLite expression index over the binding. The index covers
identity, remote version and acknowledged revision. SQLite updates it with
the binding, so there is no second checkpoint to reconcile. An older file
acquires the index on normal open. An idle check never creates a file.

The status shown after a pass or restart compares the installed binding
with the last observed catalog head. A file can be waiting for an incoming
version even with no outgoing edits. Pending edits, prepared uploads and
receipt gaps share the same durable work check for status and eviction.
For a budget in Trash, only an outstanding job or receipt counts as pending.
A retained edit for local recovery does not queue another upload.
When a download fails, the content stays queued until the client installs
the observed version. A device can only report changes it has learned about.

Only a clean active file at the exact same account, generation, epoch,
budget, incarnation, version and local revision can skip loading its
ledger. Prepared requests, catch-up, local edits, saved notices and lifecycle
work use the normal path. Files marked as needing a newer version also
take that path so an updated app can validate them before enabling edits.
The observation expires at the end of the pass.
A later local commit schedules another wake. The socket and periodic repair
both enter this same path.

## Ordered edit regression tests

Run `node web/scripts/sync-v2-checks.mjs --structural --execution` after
building the native QA client. Add `--live-off` to disable notifications and
fast saves for a repair-only run. With the tagged QA executable supplied via
`--old`, run `--only MIXED,MIXED-LIFECYCLE,MIXED-IMPORT,PAUSE,WIRE` to check ordinary
edits, a lost reply, upgrade, restore, imported budgets, deferred incompatible
saves and the one-way switch to effects. The matrix covers a disconnect
before commit and a lost successful response.

From the project root, run the storage tests and the three-client scenarios
with the web dependencies installed. Linux also needs the D-Bus development
headers and pkg-config. On Ubuntu, install `libdbus-1-dev` and `pkg-config`.
The scenarios start a local Worker and use synthetic accounts.

To check sustained contention, run the following with the current `sync_qa`
example built. The first run records each device's pending queue every seven
saves and checks for progress while all three writers are active. It advances
the disposable rate-limit window if the accelerated run exhausts it. The second
checks progress at the slower four-second publication cadence. The third
uses a pre-change binary that supports the existing upload journal, switches
versions with a rejected commit pending, loses a retry reply and restarts.

```sh
node web/scripts/sync-v2-instances.mjs --rounds 1000 --contention --large-transactions 50000 --discard-fixture
node web/scripts/sync-v2-instances.mjs --rounds 42 --contention --race-interval-ms 4000 --discard-fixture
SYNC_QA_BEFORE_TURNS=/path/to/2aca5277/sync_qa node web/scripts/sync-v2-instances.mjs --rounds 10 --discard-fixture
```

```sh
cargo test --locked --manifest-path crates/Cargo.toml -p urbudget-core --test ordered_storage --test ordered_edits --test atomic_operations
cargo test --locked --manifest-path crates/Cargo.toml -p urbudget-sync-transport
cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa --features keyring
node web/scripts/sync-v2-checks.mjs --actions
node web/scripts/sync-v2-checks.mjs --actions --live-off
node web/scripts/sync-v2-checks.mjs --atomic
node web/scripts/sync-v2-checks.mjs --atomic --live-off
sh docs/plans/2026-12-21-sync-architecture-audit/replay.sh
node web/scripts/sync-v2-checks.mjs --ordered
node web/scripts/sync-v2-checks.mjs --ordered --live-off
node web/scripts/sync-v2-checks.mjs --only PAUSE,WIRE,FACTS-REBASE
node web/scripts/sync-v2-checks.mjs --only LEGACY-NINE
# Set SYNC_QA_TAGGED to sync_qa built at 6353eee2 and SYNC_QA_RELEASED to
# sync_qa at 58125b25. Set SYNC_QA_COMPAT_BINARY to a separate sync_qa built
# with --features keyring,compatibility-release. The Linux job builds all three.
# The December preview lacks resource support. It must request an upgrade for
# a promoted file and preserve its own queued work across that upgrade. The
# compatibility client must continue syncing private budgets and settle a
# lost receipt after a different budget is shared.
# SYNC_QA_PARALLEL controls how many independent sharing scenarios start
# together on one Worker. Use 100 to stress concurrent setup across the suite.
node web/scripts/sync-v2-checks.mjs --only X02,FIELD-UPGRADE --old "${SYNC_QA_TAGGED:?}"
URBUDGET_OLD_QA="$SYNC_QA_TAGGED" node web/scripts/sync-v2-approval.mjs
SYNC_QA_RECOVERY=1 SYNC_QA_CONTINUITY=1 node web/scripts/sync-v2-instances.mjs --sharing --live
node web/scripts/sync-v2-instances.mjs --live
node web/scripts/sync-v2-protocol.mjs
```

For local preview comparisons, `SYNC_QA_PREVIOUS` must point to a sharing client
from before the upload journal. The continuity upgrade uses a different client,
`SYNC_QA_PRE_CONTINUITY`, which already reads journals but predates shared receipt
validation. Leave both unset to run current-client checks without preview builds.

## Foreground change notifications

`GET /api/v2/sync/live` is an optional WebSocket upgrade. The Worker advertises
`live` and `fastSaves` independently in bootstrap. The native client uses the HTTPS
site's WSS origin, the HTTP bearer header and the registered installation, generation
and epoch headers. It rejects insecure production addresses. The server rejects
browser origins, cookie-only upgrades, query parameters, inactive installations and
stale scope. The Worker chooses the recipient from the authenticated session.

The isolated test configurations register `SyncLive` with the `SYNC_LIVE`
binding and `sync-live-v1` Durable Object migration. The deployment template
keeps both commented out pending a separate rollout. Its socket
attachments survive hibernation. A recipient may have up to 32 sockets and an
installation up to three. Each lease lasts 15 minutes. The object checks the
session, installation and current account scope at delivery and expiry. A logout,
retirement, account deletion or account reset also causes revalidation. An
application heartbeat carries only `ping` and `pong`.

After registration the server sends `{"v":1,"type":"ready"}`. The client always
reconciles over HTTP. A newly committed budget event can send
`{"v":1,"type":"changed","epoch":"example","through":"42"}`. Only the actual
event insert can trigger this, including maintenance purges. Delivery is best
effort. The normal journal, snapshot, receipt and editor checks still determine
what to download, apply and acknowledge. Never use a hinted sequence to advance
a local cursor. Never publish a budget ID, name, amount or ciphertext in a hint.

The Rust service owns the socket, wake coalescing and retry of unclaimed offers.
`sync_wait` is a bounded foreground wait outside the command queue. Every host
continues its periodic and foreground HTTP recovery. Local database commits trigger
the save timer. New work during a pass survives completion. Releasing the
last local editor wakes the service immediately only when a download for
that budget was deferred. Discards with no deferred work are silent.

An accepted HTTP receipt can suppress the matching socket echo only if it
covers the next contiguous sequence for the same account and catalog epoch.
A gap still triggers reconciliation. The in-memory suppression never advances
the stored journal cursor. A continuing foreground pass holds the listener
lease through long HTTP requests. Stopping the host still cancels the lease.
Mobile hosts recheck the fallback interval every 30 seconds after sign-in or
migration while retaining the five-minute cadence for legacy clients.

### Enablement and rollback

See the [release handoff](../docs/plans/1.2.0-rollout/STATUS.md) for the effective policy.
Keep the registered binding and class in every recovery deployment. Verify upgrades, hibernation,
lease renewal, receipt replay and disabled-channel recovery. For an observation
run set `SYNC_LIVE_ENABLED=1`, `SYNC_LIVE_SHADOW=1` and `SYNC_FAST_SAVES=0`.
The Worker sends `shadow-ready` and `shadow-changed`. These have no scheduling
effect. The fixed log message `sync_live_shadow_sent` counts send attempts and
cannot prove the client applied a change. Set `SYNC_LIVE_SHADOW=0` for active
delivery. Test `SYNC_FAST_SAVES=1` separately.

`SYNC_LIVE_PERCENT` and `SYNC_FAST_SAVES_PERCENT` are whole percentages
from 0 to 100. Missing or invalid input selects nobody. Faster saves require
live eligibility and stay off in shadow mode. Both use a stable bucket per recipient so each person's
devices participate together. Start at 1%, compare to controls, then consider
5%, 25% and 100%. Keep the faster group within the validated live cohort.

Each local budget has its own save timer. The normal quiet interval is two
seconds with a 15-second batching deadline. Faster saving uses 450 ms and a
four-second deadline. Sustained batches are spaced at least four seconds
apart after the initial burst. Automatic passes can read immediately on a
peer notification and publish only due batches. Once a file is due, a save
during bootstrap cannot revoke its turn. A later save also retains a wake
in case the request was already sealed. An explicit sync can flush pending
batches.

Prepare throttling stays account-wide. Bootstrap exposes `prepareRetryAt`
after the limit is exceeded. New writes stay queued while reads continue.
A merge commits the new parent, saved budget and dirty flag together in
SQLite. The ordinary sender freezes the request when it can publish.
A pending lifecycle job can wait in SQLite too. An outstanding budget
request cannot block verification of the existing key during backoff.
Key setup and reset still require verification of the pending key.
If a commit response was lost, the client can check
`GET /installations/:id/receipt` once per 30 seconds for the same operation
and retry window, even across restarts. The client verifies the installation,
sequence, operation and digest before acknowledging delivery. Unlock and
background recovery use the open store for that budget, preserving the
active draft and revision guard. Existing clients ignore the new fields.

Disable fast saves first for upload pressure. Disable live upgrades and delivery
for connection problems. Clients learn the flags on HTTP catch-up. Retain the
Durable Object registration, SQL journal, pending operations and receipts.
Keep the retired v1 sync paths returning HTTP 426. The separate recovery
import stays closed. Check real device behavior, connection cost and battery impact separately.

### Budget identity and personal access

| Field | Purpose |
| --- | --- |
| `budgetUid` | Opaque server identity, unique across accounts. A restore changes the incarnation and retains this ID. Creating a copy or re-enrolling a budget after a destructive key reset creates a new resource. |
| `user_id` and `budgetId` | Existing personal address used for authorization, encrypted content and history. The same budgetId can exist under two owners. |
| `incarnation`, `version` | Lifetime and order within the existing stream. |
| Library `id` | The local file on this device, including an unpublished budget. |
| Live recipient | The account receiving the catalog notification. |

A bootstrap advertising `budgetIdentities: 1` triggers one catalog refresh for
upgraded clients. Older events and Workers can omit `budgetUid`. Until it is
available the client leaves the ID absent. No device invents one from the owner,
local path or name. The [identity table](migrations/0026_budget_identity.sql)
is the point of reference for future membership. Knowing an ID grants no access.

Today, all reads and writes are still personal. Sharing will require explicit
membership, per-budget keys, authorization at read and commit, and durable feed
entries for authorized recipients. Subscribing a second account to an owner's
entire channel would expose private activity.

Fresh Start and Recover as a copy resolve the source owner in the transaction
that creates the new library row. The same owner can recover a detached file
when the library retained its origin. A foreign, private, signed-out or
unattributed copy is marked device-only before file initialization. Future
sign-ins cannot enroll it automatically. Explicit Add to account remains available.
An ordinary new budget still follows the normal enrollment preference.

## Routes

| Route | Request and result |
| --- | --- |
| `GET /bootstrap` | Account ID, protocol, nullable key generation/salt/check, `secret` (what the key is made from: `"code"`, `"passphrase"`, or null with no key), `recovery` (`{salt, wrapped}` or null), catalog epoch/highwater/minCursor, entitlement and flags. Requires account authentication but no installation header. |
| `PUT /pairings/:id` | `{wrapped, keyGeneration}`: the account key sealed for a one-time device code, kept five minutes. `id` is 32 hex characters made from the code. At most 3 waiting per account and 30 an hour; 409 `sync_key_changed` for another generation. Either protocol, no activation needed. |
| `GET /pairings/:id` | `{wrapped, keyGeneration}`, deleted in the same statement, so it is handed out once. 404 `pairing_not_found` when absent or expired. |
| `GET /pairings/:id/state` | `{waiting}`. Reads only: the device showing the code learns it was collected. |
| `DELETE /pairings/:id` | Takes an uncollected message back. Idempotent. |
| `PUT /recovery` | `{keyGeneration, salt, wrapped}`: a replacement recovery code's copy of the key, replacing any earlier copy. Protocol 2 only; 409 `sync_key_changed` for another generation. The key, its generation and every head stay as they are. |
| `POST /installations` | `{installationId, device?}` with a client-generated random ID and what the device calls itself (64 characters kept). Returns `lastSequence` and last terminal `receipt`. Re-registering never resets a sequence, and renames the device. |
| `GET /installations` | The account's devices: active installation IDs, names, creation times, last contact, optional platform, app version and last reported successful sync, last sequences, update capability and pending mutations. Leaves out the devices a key reset cut off until they sync again with the new key. |
| `POST /installations/synced` | Optional report scoped to the current generation and catalog epoch. Requires matching active registration, platform and app version, with no staged upload. Returns 204 without allocating a sequence. |
| `DELETE /installations/:id` | Retire an installation with no pending mutation; idempotent once retired. Retains its sequence and receipt, prevents registration or new mutations under that ID, and frees active-device capacity. |
| `GET /installations/:id/receipt` | Last terminal receipt plus pending sequence/digest/expiry. |
| `GET /catalog/snapshot` | Active heads and a highwater read in one SQL snapshot. |
| `GET /catalog/changes?after=&through=&limit=` | Immutable events through a fixed bound, `cursor`, and `hasMore`; 410 requires resnapshot and known-ID reconciliation. |
| `POST /budgets/status` | `{ids:[...]}` (at most 100); authoritative head or null for each ID. |
| `GET /trash?after=` | Recoverable trash, keyset pagination with `next`. |
| `GET /budgets/:id/edits/:edit?incarnation=` | Read one accepted edit ID, version, ordinal, operation ID and digest for the active account and incarnation. |
| `GET /budgets/:id/content?version=&incarnation=` | Exact version bytes plus `X-Sync-Payload` containing the original encrypted descriptor/AAD context. Missing referenced storage is 503, never inferred deletion. |
| `POST /mutations/:sequence/prepare` | Complete immutable manifest; returns prepared state/digest/expiry/blobReady or terminal receipt. |
| `PUT /mutations/:sequence/blob` | Exact sealed bytes, `X-Sync-Digest`; R2 verifies checksum while consuming a bounded known-length stream. |
| `POST /mutations/:sequence/commit` | `{digest}`; atomic CAS/head/event/object adoption/terminal receipt. |
| `POST /mutations/:sequence/cancel` | `{digest,manifest?}`; exact manifest required if prepare never arrived. Checks authenticated account/installation, operation ID, known kind, canonical digest and sequence fences, then records a cancelled receipt without applying the body. Malformed or oversized payload descriptors can therefore be safely cancelled. Existing terminal receipts replay unchanged. |

Bootstrap, prepare, and content commit refresh due Google Play receipts using the same leased, cached,
three-second-bounded refresh as the account endpoint. This lets a renewed
subscription resume publication without waiting for hourly maintenance or opening
account settings. Provider failure still leaves bootstrap and existing-data reads
available; it does not grant unverified entitlement. Commit replays its existing
terminal receipt before contacting the provider.

Scoped catalog/status/trash/content reads require `X-Sync-Generation` and
`X-Sync-Epoch` (equivalent query parameters are accepted). Mutation requests
require `X-Sync-Installation`. A catalog snapshot or changes request that names
its installation notes it as seen at most every two minutes unless the profile,
capability or key access changes. `X-Sync-Unlocked`
says whether the device holds the account's key (`1`) or asks while locked
(`0`, not noted). A device a reset cut off is listed again only on `1`. Old receipt replay precedes entitlement, head,
generation, and publication-pause checks.

`lastSeenAt` records contact. Only a completion report advances `lastSyncedAt`.
A client sends one after an unlocked pass finishes without unresolved budgets
or an outstanding delivery. It throttles quiet automatic passes for two minutes.
The optional request runs separately from delivery. Closing the app or losing
connectivity can leave the displayed time behind until a later pass. A key reset
clears the time, and a delayed report from the previous generation is rejected.

There is one pending mutation and one retained last terminal receipt per
installation. The next sequence is legal only after its predecessor is locally
acknowledged. Older sequences, gaps, reused digest mismatches, and retired IDs
fail closed. Different devices changing the head cannot invalidate that last
receipt. A restored filesystem clone must reconcile rather than reset the fence.

The client does that by taking a new identity. On `stale_sequence` or `sequence_reused` for a
request the server has not answered, the data folder was restored from a backup or copied, and
another run of it went on syncing under the same identity. The client drops that request with
the identity (`Budgets::replace_installation`), registers a new installation counting from 1,
and runs the pass again. The request is never replayed under a new sequence, because the other
run may have had it accepted and built on it. What it carried is still local, as unsynced
budget changes or a pending lifecycle job, and goes again through the usual version checks and
merge. This is narrower than quarantining the clone for review, on purpose: nothing local is
lost and nothing is published without those checks.

Lifecycle actions (trash, restore, purge) wait while a delivery is unsettled. The client never
finishes or supersedes a job locally while the server's answer for the slot is unknown, so a
real receipt can't arrive for a job already recorded with another outcome. An editor checkpoint
holds incoming changes to its budget only while the process that wrote it runs; one left by a
process that died stays as a draft to recover. Replacing a budget with another incarnation
still waits for every draft, and a clean budget held back reads "waiting", not "synced".

Budget manifests identify account/installation/operation, key generation/epoch,
budget ID, expected version/incarnation, and optional new incarnation/payload.
Create uses expectedVersion `"0"` and `newIncarnation`. Restore identifies the
current tombstone in `source:{incarnation,version,sha256}` and supplies newly
encrypted bytes with a fresh incarnation. `source.sha256` can be null for migrated
legacy content. Its original decrypt context is in `head.payload.context`.

The original v2 payload context is shown below. Converted budgets also include the authenticated `writer` field.

```json
{"format":"v2","accountId":"...","keyGeneration":"0","budgetId":"...","incarnation":"...","operationId":"...","parentVersion":"0"}
```

Recursive key-sorted compact JSON is hashed with SHA-256. Clients persist both
the manifest and exact sealed bytes before sending; retries cannot reseal with
a different nonce. Control kinds are `keySetup`, `keyReset`, and
`migrateProtocol`; they use the same sequence and receipt protocol.

## Device approval and the recovery code

The account key is `Argon2id(secret, salt)` on both protocols, whatever the secret is: a
passphrase someone chose, or a recovery code the app made (24 characters, 112 random bits).
`keySetup` and `keyReset` carry `key: {salt, check}` as before, with an optional
`secret: "code"` that only tells other devices what to ask for. So an app from before recovery
codes unlocks any account: the code typed as shown into its passphrase box makes the same key.

A device that syncs hands the key to a new one through `/pairings`: it seals the key with a key
made from a one-time device code that travels between the two screens (camera or keyboard) and
never reaches the server. The server keeps the sealed key for five minutes and hands it out once.

`/recovery` holds at most one recovery copy per account: the key sealed with
`Argon2id(replacement code, its own salt)`, for someone who lost their recovery code or passphrase
but still has a device that syncs. `keySetup` and `keyReset` clear it, and a reset also deletes
the account's pairing messages, including during a reset before import.

None of what the server holds for this opens a budget: `salt`, `check`, the recovery copy and a
pairing message all need a secret the server never sees. The design, the engine's calls and the
threat table are in `docs/plans/2026-11-24-sync-device-approval.md`.

## After a key reset

`keyReset` deletes every head, moves the account to the next key generation and a new catalog
epoch, and answers every other installation's pending request with `invalidated_generation`.
Everything sealed under the old key is gone from the server, so each device's own copies are
all that is left of the account's budgets.

The installation that asked for the reset puts its budgets back by itself. When its `keyReset`
receipt is applied, the client notes the generation that reset made (`reenrollAfterReset` in the
account's saved state). The sync pass that follows, which `sync_reset` runs before it answers,
enrolls each budget that was syncing on that device again: the file lets go of its binding and
of any upload prepared for the old identity (`Store::detach_sync`), the catalog gives the budget
a new id and incarnation (`Budgets::reenroll`), and it uploads as a `create` under the new key
with its content as it was. This step needs neither the network nor the content key, so offline
or without a subscription the budgets stay active and upload when they can. A reset whose answer
was lost ends the same way, whether a retry of `sync_reset` or the next sync completes it,
because the note is written where the receipt is applied.

Budgets with unsaved drafts, protected files, or unresolved state from a
pre-upgrade client stay as recoverable copies. An automatically merged
budget re-enrolls normally. The pass that enrolls the
others leaves these as they are, and the pass after it keeps them as copies. Keeping a budget
closes it if it is open, and the pass inside `sync_reset` reports to no one, so that is left to a
pass whose report the app acts on. A budget that isn't downloaded to that device has nothing
there to upload.

Every other device keeps each budget that was syncing as a copy (`lifecycle == "recovery"`,
Recover as a copy in the budget library), and once unlocked with the new key it receives the
resetting device's budgets as new ones. It never enrolls its own copies again. With the heads
gone, no device can show that its copy is the same budget as another device's, so two devices
adding theirs back would put each budget in the account twice. If another reset has replaced the
generation before the pass runs, the note is dropped and that device is one of the others.

Nothing from before a reset is published again: no budget id, no incarnation, and no upload
prepared for one. An app from before this change keeps its own budgets as copies when it resets.

## Retention and limits

The initial limits are 50 active budgets, 1 GiB referenced content including
trash, 50 MiB per encrypted payload, 200 MiB pending staging reservations,
100 active installations, and 64 KiB control JSON. Retiring an installation
requires resolving or expiring its pending mutation first; retirement never
resets or removes its sequence fence. Payload metadata must be unpadded ASCII
base64url, at most 2,048 characters. Staging expires after
one hour; trash content and immutable catalog events are retained 30 days.
Account and admin usage summaries count active budgets across both protocols,
include retained trash in storage bytes, and exclude purged content. The support
view identifies trash and v2 key setup without exposing key material.

Tombstones and installation sequence fences are retained. Retired object ledger
metadata can be compacted after 30 days because it is not the identity fence.

Rejected prepares do not allocate object or garbage rows. Accepted prepares
reserve their bytes atomically, including the new reservation in the 200 MiB
staging limit.

Event compaction only updates accounts whose minimum cursor advances.
Compaction racing a page read returns 410 to prevent skipped events.

## Concurrent private edits

The catalog names immutable bytes. An ordinary whole-budget save keeps the
displaced descriptor and key available to its private owner for up to 120
seconds, limited to eight versions per budget. The database records this in
the same transaction as the replacement. Requests recheck the live session,
generation, epoch, owner, incarnation and exact version after reading R2.
The response describes the requested version even when a newer save won
during the read. No cursor advances past an unseen event.

Trash, restoration, generation changes, ownership changes and promotion end
the window. Stream pages and shared or explicit recovery reads keep their
current-head checks. Maintenance prunes expired descriptors, and a delayed
sweep cannot extend access. The 31-day disaster recovery table grants no
application reads. Both features reference the original bytes.

On HTTP 409 `version_changed` from an ordinary content GET, the updated
client requests scoped status for that budget. A strictly newer active version
under the same identity and access can restart the entire read and merge up
to twice. A third advance queues the budget for the normal contention timer.
The verified base and local edits survive a restart. Stable-head errors,
authentication changes, mismatched descriptors and missing bytes remain
visible. An older client can still show a warning outside the read window.

When a released client already has an active private upload reservation for
the same parent, the updated writer yields for up to six seconds from its
creation. Both prepare and commit check the reservation. The updated writer
uses the ordinary conflict receipt and rebase path. A crash cannot renew a
reservation by replaying it. Writes still require the exact parent. Two
released clients can still report write conflicts, as can a released client
that starts from a stale parent after the other save has committed.

## Encrypted file recovery

D1 bookmarks contain references to immutable ciphertext in R2. Keep superseded
files for **31 days** after the last reference is released. This covers the
[maximum D1 Time Travel window](https://developers.cloudflare.com/d1/platform/limits/)
plus one day of margin. The database clock determines eligibility. A recovery
record grants no download rights and makes no second copy of the file.

- Replacing a legacy or current snapshot, dropping a verified upload, or removing
  a history page, conversion backup or shared checkpoint records its key in
  `sync_recovery_files`. Later release from history restarts the clock. Listing
  files and retrying cleanup leave the clock alone. Staging protects its files
  until the reservation is resolved, even when expiry processing falls behind.
- Permanent purge (including trash expiry), key reset and account deletion
  release matching holds for erasure. A restore spanning erasure may have missing
  files. Preserve erasures during disaster recovery. Older v2 queue entries may
  have only an owner, so individual budget purges cannot identify those keys.
  Unknown inventory may have no owner after a rewind. Those keys age out normally.
- Maintenance releases up to 10,000 expired holds per run into the durable
  deletion queue. Both inline and scheduled cleanup check all references before
  retirement. R2 failures leave work queued. Each sweep handles up to 20 batches
  of 1,000 keys with a ten-second budget between batches. Inventory scans pages
  of v2 keys. Files absent from the restored ledger and queue receive a full
  window from discovery. This protects later recovery points during a rewind.
- Before rollout estimate storage from the total bytes replaced over 31 days,
  including whole private snapshots. Monitor bucket size, the oldest overdue
  hold and deletion backlog separately from active budget usage. Check bucket
  lifecycle rules and every other writer for independent deletion paths.

### Rollout and restore

Before switching traffic, check the Cloudflare account's remaining D1 read and
write capacity, including consumption by temporary databases. A separate D1
database in the same account shares the daily allowance. For a sustained rehearsal
use local storage or a separate test account with its own allowance. Per-database
24-hour totals alone cannot establish remaining capacity.

If D1 refuses writes, a valid session and unchanged device registration can
still read the catalog. Uploads and required registration changes must wait
for capacity. Rolling back the Worker or restoring a database does not refill
the account's allowance. Check the actual HTTP responses in addition to the
locally cached budget, then verify that edits saved on both old and new clients
during the interruption arrive once after restart.

1. Copy [sync-retention-bridge.ts](scripts/sync-retention-bridge.ts) into
   `web/scripts/` of the pinned released source and use it as the temporary
   Worker entry point. It defers R2 deletion so the released retry queue survives
   migration. Drain earlier fetch and scheduled handlers, verify the queue and
   file bytes, then take the first protected bookmark. The bridge cannot recreate
   files deleted before it took effect.
2. Apply outstanding migrations through 0039. Verify queue coverage, then replace
   the bridge with the compatible Worker on all request and maintenance paths.
   Check held keys and hashes after cleanup. Never roll back to a deleter that
   ignores recovery holds.
3. For a disaster restore, stop writes and cleanup, drain in-flight work and
   record the current bookmark before rewinding D1. Keep R2 intact. Use the
   bridge if the restored schema predates 0035. Reapply outstanding migrations
   before starting the compatible Worker. Reconcile erasures and verify every
   referenced file, including trash, history and ready uploads, before serving.
   Check both client versions, pending receipts and new writes before resuming
   cleanup. A rewind discards later database changes and requires reconciliation.
   Use a compatible Worker fix for an ordinary deployment rollback.

## Local verification

`wrangler.sync-v2-local.jsonc` uses a dummy database ID, synthetic email delivery,
and isolated local D1/R2. The scripts always pass `--local` and store unique
state beneath `.wrangler/sync-v2-qa/`. No production data or endpoints are used.

```text
npm run check
node scripts/sync-v2-protocol.mjs
node scripts/sync-v2-checks.mjs --only FIELD-MERGE
node scripts/sync-v2-checks.mjs --only FIELD-UPGRADE --old <path-to-pre-field-sync_qa>
node scripts/sync-v2-instances.mjs
node scripts/sync-v2-instances.mjs --preflight
node scripts/sync-v2-instances.mjs --preflight --live-off
node scripts/sync-v2-instances.mjs --live
node scripts/sync-v2-instances.mjs --live --latency-samples 20
node scripts/sync-v2-instances.mjs --shadow
node scripts/sync-v2-instances.mjs --live-off
node scripts/sync-v2-instances.mjs --rounds 300
node scripts/sync-v2-instances.mjs --rounds 300 --large-transactions 50000
node scripts/sync-v2-instances.mjs --legacy
node scripts/sync-v2-approval.mjs
```

The live suite uses the native scheduling contract after setup. It waits for
the service to request a pass, applies edits through the normal local API and
checks both peers without a polling helper. The optional timing run records
`latency.json` in the synthetic trace directory. Results measure from a saved
edit to observation in both peer stores on loopback. They exclude rendering,
mobile radio latency and WAN throughput.
The two repair modes run the local Worker with normal save timing. They require
the receivers to stay idle until the harness exercises the host's 30-second HTTP
timer, then verify identical budgets. A separate desktop test drives the actual
React timer with a fake clock.

The instance suite needs the current
`crates/target/debug/examples/sync_qa` (`sync_qa.exe` on Windows) built from the Rust workspace. It runs
three separate processes/data folders behind fault proxies. Default stress is
210 edits; `--rounds 300` performs 900 edits. It checks full budget equality,
individual transaction preservation, editor recovery, automatic resolution of
competing edits, backup contents, restart after lost commit response, save during a paused commit,
late old-incarnation upload, eviction, deletion/restore, 5000 transactions, and
empty-library restart. It also tests locked receipt recovery, expired entitlement,
key reset during upload, a key reset on the device that asked for it (its budgets back in sync
when `sync_reset` answers, other devices receiving them and keeping their own copies to recover,
a lost answer completed by a retry and by the next sync, and a draft
kept as a copy), offline deletion undo, concurrent restores and automatic
cancellation of stale deletes, private creation, account switching and durable
rate-limit recovery. It also checks independent edits alongside competing card links,
a data folder restored from a backup (new identity, both runs' edits kept), a restore held back
by the server and asked for again, an editor checkpoint left by a process that has restarted,
unrelated downloads during blocked publication, safe cancellation of malformed candidates,
unreadable-cache isolation, and downloading without changing the selected budget.
The suite also interrupts a content read across restart, exercises offline
restores across two deletions, follows a restore after eviction and checks
paused publication, receipt recovery and resumption with three clients.
`--large-transactions` changes the default 5,000-row large-budget
case. The rate-limit test advances only its disposable database window; production
limits remain unchanged. `--legacy` exercises real native v1 encryption and ancestry migration.
What protocol-1 apps left on the server and on each device comes from a writer built only for tests
(`cloud::legacy`, reached through `sync_qa`'s `qa_legacy_setup`, `qa_legacy_publish` and
`qa_legacy_download`), since the apps no longer sync there. It covers old email-only session
backfill, a Worker without v2 routes and one with the flag off (nothing syncs or registers, and the
sync says why), a budget published at two revisions, a device that moves only after another has rewritten the migrated head (its
copy links and both devices' edits are kept), and a stale legacy device returning after restore
(its copy stays local and its row says so). It also checks the move
offer (`upgradeAvailable`, none while activation is refused), a locked device refused without
the passphrase, a move with only the saved v1 key, one with the passphrase, and a device unlocked
on v1 adopting its saved key after the account moved elsewhere, and a passphrase reset on an
account still on protocol 1, refused while activation is off and moving the account at once while
it is on. Scheduler wakes are driven through `sync_now`; this
does not substitute for desktop/mobile background-lifecycle testing. Each run
saves a device trace under `crates/target/sync-v2-instances/`. To also retain
the disposable Worker state set `KEEP_SYNC_QA=1`.

`sync-v2-approval.mjs` runs device approval and the recovery code through the same real
processes, each account on its own devices: a first setup that makes a recovery code and keeps it
through a restart until it is confirmed saved; a second device unlocked by a typed device code,
handed out once, with a typo caught before any request; a new device's own code approved from a
device that syncs; the recovery code typed on this app and as a passphrase on an older one; a
replacement code that changes neither the key nor any head; a reset that retires the old code, the
recovery copy and a waiting approval; a device that can't unlock resetting, with its budgets back
in sync when the reset answers; a setup whose answer is lost and still ends with its code
shown; an account with a passphrase that keeps it and gains approval and a recovery code; and
protocol 1: nothing unlocks or changes while activation is off, and an approval moves the account
to protocol 2 once it's on. It does not cover a
camera, which only a device has.
