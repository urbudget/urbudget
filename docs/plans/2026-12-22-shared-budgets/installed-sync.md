# Shared budgets after the external review

Local branch `codex/shared-budgets-unified`, 23 December 2026. The starting point was `a7d7c2f1`. [Sync continuity](sync-continuity.md) describes the first set of fixes in `9d1a3203`. This follow-up replaces the format 6 trial with a single supported storage path. Public sharing and conversion remain disabled. No production data, rollout setting, server schema or application file needs a conversion.

## Recovery for an invited editor

An unlocked editor can use **Recover as a copy** on a budget set aside after local verification failed. The file must identify that editor's account. The catalog must record the same original account, a detached recovery entry and the projection mismatch. The service checks the file permit and catalog provenance again before creating a device-only budget with its own identity. It copies the saved rows, editor checkpoints and available recovery draft. The original remains available if interrupted. No invitation, resource binding or right to restore the shared original transfers to the copy. A live budget, a viewer and a locked or different account do not qualify. Membership withdrawal has its own protected recovery path.

## Interrupted recovery and upgrades

The [recovery publisher](../../../crates/urbudget-core/src/budgets/recovery.rs) serves owners, detached editors and former members. Each path must authorize the source. The catalog reserves a destination for the source snapshot and its access scope. Until publication, that destination is absent from both library and sync listings. The budget, any unfinished editors and any recovery journal commit together in the first SQLite revision. Copied drafts have no live editor.

| When an interruption occurs | What happens on restart and retry |
| --- | --- |
| Before the first revision commits | SQLite rolls back the entire write. Retry from the original after freeing space or unlocking. |
| After the file commits, including after the directory moves | The catalog reservation keeps the file hidden. An authorized retry checks the saved budget and every draft before reusing it. |
| After publication, before the host receives the result | Repeating the request returns the same copy. Opening, trashing or moving the copy ends that retry period. |

For a former member, publication and consumption of the encrypted source share a catalog transaction. The copy stays on the device. For an ordinary set-aside file, the original remains available. Permanently deleting a source also discards its unpublished files. Published copies are independent.

The catalog change is additive. Existing published budgets keep their state. An older initialization still in progress may have saved the budget before its drafts. Startup preserves an ambiguous file for review and keeps it out of sync. The prior encrypted handoff wrote drafts first and retains its existing completion rule. An older copy already marked complete has no record of how many drafts were expected. Recover again from the original if fields are missing.

## An edit that crosses an upgrade

The engine writes a versioned result beside the instruction and inverse in the same SQLite row and transaction. A result records accepted field and structural changes, binds them to the exact authored operation and fingerprints the input it read. Its checksum detects mismatched local records. Account authorization and encrypted delivery checks remain independent.

* Sending and receiving read the typed queue. On matching input the engine restores saved effects, checks current writer and row lifetimes, and computes the recipient's permitted view. The result stays out of edit IDs, request proofs, public pages and catalog receipts.
* Changed inputs need conflict resolution. Replacing a category, for example, must include assignments another device added since the save. Stage 6.9 retains the version 6 transitions for released snapshot imports, conditional undo and edits that need conflict resolution. Development-only versions 1 through 5 are rejected. An older client can discard the optional record on a rewrite. No step assigns existing edits new IDs or rebuilds a prepared request.
* Preserve historical transitions **and the helpers they call** when changing new budgeting rules. A new execution version needs explicit dispatch and upgrade tests. Never change a previous version's meaning in place. The fixed v6 test starts with literal instructions, so a future writer cannot quietly change the test expectation as well.
* A damaged result stops at queue read, before conflict handling. A newer result requests an update. An unexplained difference between the saved rows and their verified projection still takes the recovery path.
* Typical single-row posting changes fingerprint one row. Structural and compound edits can fingerprint the full ledger and record larger effects. The digest streams through the serializer. This work does not give every edit a constant memory or time bound.

## Device removal

On desktop, iPhone, iPad and Android, choose another registration in **Account & sync** and confirm removal. Names can repeat after reinstalling. The engine uses the installation ID and a fresh unlocked account session. The Worker checks account ownership, refuses the current installation and atomically excludes staged writes. Repeating a completed removal is safe. Retiring an outdated registration releases the update wait on the next reconciliation if no other old registration remains.

Removing a registration preserves that device's files, login and key. An updated installation may register again. Use the separate account and key controls for a lost or compromised device. A returning device settles any existing delivery before obtaining a fresh installation identity.

## Storage and display consistency

The format 6 reader, writer, feature flags, alternate delivery pipeline and test runner have been removed. The historical experiment is available in Git. Unit tests exercise the installed storage path. Storage protocol 5 remains the upper bound. The writable open checks the version before migration and again after taking the SQLite write lock. Checkpoint, suffix, receipt and pending-work reads share a consistent snapshot. Catalog reconstruction uses the effective suffix version.

An open budget's revision now accompanies completed local sync reports. A background worker may commit a change before the foreground sync starts, leaving that pass with an empty change list. Each app compares the observed token with its displayed budget identity and revision. Access changes and switches still use the full refresh path. Older reports retain their existing behavior.

## Local reproduction

In a disposable checkout of `a7d7c2f1` the supplied checks reproduced both the editor error and a healthy projection being rejected. The prototype was evaluated separately. The branch uses the existing authored journal and delivery protocol.

```sh
cargo test --locked --offline --manifest-path crates/Cargo.toml -p urbudget-services --test random_synced
SYNC_QA_RECOVERY=1 SYNC_QA_ONLY="MEMBER recovery" SYNC_QA_LOCAL_BINARY="$CURRENT_QA" \
  node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture
URBUDGET_OLD_QA="$PREVIOUS_QA" node web/scripts/sync-v2-approval.mjs
```

The review's two rule mutations also ran in an isolated copy. Both send and receive passed the replay check. Intentionally rewriting the historical interpreter during a concurrent rebase could change a note. The additional fixed-input test failed on each deliberate mutation and passed on the retained rules. This guards a compatibility obligation even for queues written before saved results existed.

## Qualification

* The local sharing matrix covered live updates off, shadow, live, slow saves and rollback. An initial HTTP 500 in the unlock step of the lost-receipt test did not repeat in an isolated run of all 28 live cases.
* The local Worker and real clients exercised 11 continuity, 4 projection recovery, 13 approval and registration, and 20 library scenarios. The 133 ordered, structural, execution, decision and atomicity cases and 8 tagged-client upgrade checks passed. The review's randomized workload ran eight seeds of 100 steps. Larger households exercised two mixed workloads with 50,000 transactions.
* Local storage and replay succeeded at 52,428,799 and 52,428,800 bytes. A 52,210,416-byte client checkpoint recovered after a lost blob reply and restart. These are synthetic loopback results.
* The macOS Rust workspace passed 2,303 tests with 10 ignored. Tauri passed 12 with 3 ignored. Desktop passed 1,840 UI tests with 1 skipped. The Worker passed 556 tests. The offline Linux container passed 1,822 with 4 ignored.
* Android passed 928 unit tests and the emulator household test. iPhone and iPad each ran 733 tests with 3 skipped and zero failures. Both simulator peer checks passed. The desktop device confirmation was exercised through the UI. On mobile the removal flow was compiled and reviewed, with the common command tested through the local Worker. Device removal was not tapped through on physical devices.
* Windows x64 and Linux x64 received Rust core compile checks. The iOS ARM64 and Android x86-64 bridges compiled. A native Windows runtime was unavailable. Shared string checks agreed across all 13 translations.
* Each rendered Chromium run used 50,000 transactions and 20 samples. All met the existing delivery targets and used incremental refreshes.

| Local automatic delivery | Median to display | 95th percentile |
| --- | ---: | ---: |
| Existing row, two accounts | 898 ms | 1,138 ms |
| New row, two accounts | 1,049 ms | 1,091 ms |
| New row, eight accounts | 1,114 ms | 1,131 ms |

Process interruption tests do not cover actual power loss, a disk filling during commit or physical device eviction. Simulator and emulator passes cannot establish production reliability.
