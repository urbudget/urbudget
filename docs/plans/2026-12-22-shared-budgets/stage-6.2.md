# Stage 6.2 · Incoming edits and large budgets

**Local qualification, 22 December 2026.** Keep public sharing closed. The isolated checkpoint tests use substantially less memory. The complete near-limit write and retry still need too much memory to qualify phones from desktop measurements alone. No deployment, production data, hosted checks, signed release builds or rollout changes were involved.

## Receiving a burst

* For a valid live change, the first hint sets a 35 ms deadline. Later hints can advance the observed high-water hint without pushing that deadline back. A ready connection, epoch change, explicit wake or an earlier due save can still start work sooner. The socket carries no budget edits. Only authoritative reconciliation can advance durable progress. A generic notification could include an access change, so the small wait applies to that notification too.
* A single receive can already install a verified suffix of effects atomically. A window can now skip several separate receives as well. [The in-memory history](../../../crates/urbudget-core/src/store/incoming.rs) holds at most 16 consecutive clean revisions, 256 row operations and 1 MiB of serialized transaction changes per open store. The byte limit measures serialized rows. Allocator overhead is additional. The cache drops the oldest entries first. Oversized changes trigger a full refresh.
* A request needs the exact base, the current database token and current read access. The old version-1 patch envelope carries one merged transaction patch. A replacement keeps its original position. A deletion removes any pending write and a later insertion goes to the end. The queue contains filtered rows only. Gaps, local writes, changed grant stamps, reopen, adoption, pending work, schema changes, reorders and mixed metadata edits break the chain. The clients still check the target and identity before applying a patch.
* Library opens and lifecycle responses now follow the same filtering as sync fallback. A stored import source remains available for recovery and full export. The window sees the import marker. A current light budget without hidden rows can be serialized from the store by reference. The shared runtime moves the result into the host envelope, avoiding a duplicate JSON tree on desktop and mobile. The native engine bridge and the local service harness do the same.

The two-account test publishes three distinct edits, reads them together, then skips two more notifications. Applying a single patch from either retained base matches the final snapshot. Rust also replays every base through a sequence of updates, deletions and reinsertions. Desktop, Android and Apple each check a jump across five revisions with a reinsert and an unchanged original snapshot.

## Memory and compatibility

The writer streams bounded JSON through gzip and builds one authenticated frame. The reader verifies the descriptor, identity and authentication, decompresses within the existing limit and decodes the current checkpoint directly into a typed budget. Earlier formats and unsuccessful typed decodes go through the compatibility reader, including its update-required rules. The transport caps each chunk before extending the download buffer and checks the final length. SQLite reads deserialize the existing JSON while the row is borrowed. Delivery releases redundant copies before opening the next durable record. The receive path moves its candidate and shares the existing base when values agree.

There is no disk migration, new wire version, new key format or change to checkpoint cadence. Existing frozen operations retain their original bytes. Fresh compression can produce a different byte count. A 50 MiB limit includes all 44 bytes of framing. A small delta cannot bypass the size check on a large recovery checkpoint. The 512 MiB decompressed ceiling is unchanged.

### Isolated native measurements

Peak resident memory in MiB from macOS `/usr/bin/time -l`, one fresh Rust test process per case. The same [opt-in tests](../../../crates/urbudget-services/src/cloud/v2/qualification.rs) ran against the local `e91384e7` sources and the changed checkpoint implementation. The first-party crates used optimization level 3 in the development profile. Each process constructs the fixture and holds the original budget for equality checks. The large-memo case also rejects a further 600 rows with a tiny outgoing delta.

| Synthetic case | Previous | Current | Reduction |
| --- | ---: | ---: | ---: |
| 100,000 transactions | 273.7 | 131.3 | 52% |
| 16,930 transactions with 4,096-byte memos | 423.8 | 333.0 | 21% |

The second encrypted image measured 52,379,749 bytes, 49,051 bytes below the limit. These figures isolate encoding and decoding. They exclude UI rendering, durable retries and other processes.

## End-to-end upload rehearsal

The [local protocol test](../../../web/scripts/sync-v2-protocol.mjs) uses an upgraded protocol-1 account and older ordered manifests. It stored, committed, replayed and downloaded opaque bodies of 52,428,799 and 52,428,800 bytes. SHA-256 and length matched on each read. A 52,428,801-byte descriptor, truncation and a wrong checksum were rejected. A retry after the object was complete but its ready marker was missing succeeded. Key reset still succeeded afterwards.

The [service test](../../../web/scripts/sync-v2-sharing.mjs) runs a separate private-budget case that exercises current encryption, both durable upload records and the local Worker. The proxy drops the successful blob reply, the writer restarts, then a second installation downloads the resulting checkpoint. The test checks one upload, one commit, a clean queue, every ID in order and a digest of all 16,850 random memos. The previous binary has the Rust engine from Stage 6.1.

| Writer | Reader | Encrypted bytes | Local blob request, ms | Peak writer before / after restart, MiB |
| --- | --- | ---: | ---: | ---: |
| Previous | Current | 52,210,701 | 685 | 2,134 / 2,238 |
| Current | Previous | 52,210,564 | 779 | 1,996 / 1,990 |

A final repeat after the display and host reply changes also passed with a previous reader. The 52,210,538-byte blob request took 615 ms. The first sync pass took 7.79 s including the interrupted reply, restart and catch-up took 6.32 s, and the peer download and comparison took 2.36 s. The final writer reached 2,129 MiB before restart and 1,991 MiB afterwards. The fixture uses fresh data each time. Times include local machine contention. The proxy buffers test bodies and its memory is separate from the writer samples. The desktop service processes were sampled with macOS `ps` at about 80 ms intervals. These are observed high points, not guaranteed bounds. The large immutable request and delivery slot still store encrypted bytes as JSON arrays so a previous installation can resume them. This leaves substantial pressure on memory and storage. A new representation needs an explicit compatibility and rollback plan.

## Foreground register

The production desktop frontend ran in isolated headless Chromium against the local Worker and service processes. At 50,000 synthetic transactions, all 60 saves caused one automatic read and one patch each. The observer checked the visible transaction. The existing-row test also checked the bank match and original imported payee. The two-account cases overlapped other local qualification work.

| Change | Accounts | Saves | Commit to visible p95, ms | Save start to visible p95, ms |
| --- | ---: | ---: | ---: | ---: |
| Edit an existing payee | 2 | 20 | 381 | 1,239 |
| Append | 2 | 20 | 486 | 1,399 |
| Append | 8 | 20 | 540 | 1,406 |

All three cases met the 1,000 ms commit-to-visible and 2,000 ms save-start-to-visible targets. These are foreground measurements for a single observer. Neither native WebView timing nor the slowest of seven readers can be inferred from this table. Use the [Stage 6.1 observer commands](stage-6.1.md) with the current local binary.

### Whole-service memory

For the two-account 50,000-row scenario, each process includes setup, initial sync, sharing, delivery and the harness's final full read. The owner receives the edits. The other account writes them. In three five-save runs per build, median sampled peaks were 987 MiB to 1,134 MiB for the owner and 900 MiB to 741 MiB for the editor. The owner regression persisted even after removing the extra host JSON tree. The samples give a separate peak for each process.

A separate 20-save pair also showed higher peak memory on the receiving owner. Before enabling sharing more widely, profile owner setup, promotion and repeated receives separately with allocation tracking. These samples of process RSS include freed memory that the allocator retains. They cannot establish a leak or isolate the cause. The bounded display history alone does not account for the observed difference in serialized data.

| 20 saves, two accounts | Previous | Current |
| --- | ---: | ---: |
| Peak owner RSS, MiB | 1,192 | 1,258 |
| Peak editor RSS, MiB | 1,092 | 956 |
| Commit to reader database p95, ms | 277 | 286 |

The harness used `--sharing --live --measure-shared --samples 20 --sharing-size 50000 --accounts 2 --discard-fixture` with `SYNC_QA_ONLY="timed saves"`. Track each synthetic device with `ps -o rss= -p "$pid"` on macOS, using its timed-owner or timed-peer-1 fixture suffix to distinguish the roles. The sampling loop slept 50 ms between polls for the short runs and 100 ms for the sustained pair. Polling and process enumeration add overhead. The helper process uses a separate thread for each command. Repeat on real devices before drawing conclusions about app-wide memory.

## Upgrade and platform review

The shared-engine changes retain the existing catalog, per-device delivery sequence, proof checks and transaction boundaries. Exact access and revision checks still guard partial refreshes. An unsupported checkpoint remains an update-required result, and a full read still contains the import original. A screen that cannot use the optional patch falls back to a snapshot.

* Each of four sharing configurations passed 20 scenarios. These ran with live off, shadowed, enabled, and enabled with slower saves. One rollback rehearsal passed. Eight targeted wire, migration, field merge and evidence checks passed. The legacy, HTTP repair and delivery preflight suites added 26 passes. This matrix includes the tagged build, December pre-sharing reader and Stage 6.1 engine. It covers interrupted conversions, offline edits, lost receipts, access changes, promotion, removal, owner recovery and continued private sync. The burst and Stage 6.1 in-place upgrade and reopen tests passed again after the last display changes.
* The macOS Rust workspace passed 2,232 tests with ten opt-in cases skipped by default. Both new checkpoint cases ran separately. The desktop host passed 12 with three opt-in tests skipped. The first sandboxed runs could not bind local test sockets and passed on loopback retry.
* The network-disabled Linux ARM64 container passed 1,757 library tests with four ignored by default. The shared core passed x86-64 Linux and Windows MSVC compilation checks. Windows runtime, installers and native credential stores are unverified.
* The desktop production frontend built. The UI suite passed 1,823 with one optional benchmark skipped. The two focused files passed all 26 tests after the new bridge case was added. The Worker passed 547 tests, nine additional state and delivery tests passed and the local model review passed.
* Android passed 915 JVM tests and the emulator exchange. Each iPhone and iPad simulator run executed 724 tests with three skipped and zero failures. Each also passed an isolated desktop peer exchange. The first iPad link failed when the disk filled. Generated build caches were cleared before the successful rerun.

### Reproduction

Use the [local Stage 6 build](stage-6.md) and a separate copy of the previous engine. Keep remote QA endpoints unset. The near-limit run is opt-in and needs several GiB of free space. These commands exercise the boundary inputs, including the stored retry path.

```sh
unset URBUDGET_QA_URL
export SYNC_QA_LOCAL_BINARY="$CURRENT_BINARY" SYNC_QA_PREVIOUS="$PREVIOUS_BINARY"
SYNC_QA_ONLY="a burst of incoming" node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture
SYNC_QA_ONLY="near-limit checkpoint" node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture
node web/scripts/sync-v2-protocol.mjs --near-limit
```

Swap the two binaries for the opposite direction. For the isolated tests, build the library test binary once. Run each filter separately in a fresh process with the executable path printed by Cargo.

```sh
cargo test --offline --locked --manifest-path crates/Cargo.toml -p urbudget-services \
  --features keyring --lib --no-run \
  --config 'profile.dev.package.urbudget-core.opt-level=3' \
  --config 'profile.dev.package.urbudget-services.opt-level=3' \
  --config 'profile.dev.package.urbudget-sync-transport.opt-level=3'
/usr/bin/time -l "$TEST_BINARY" checkpoint_register_100k --ignored --nocapture
/usr/bin/time -l "$TEST_BINARY" checkpoint_near_limit --ignored --nocapture
```

Keep the [Stage 6 release gates](stage-6.md#release-blockers). In particular, measure peak memory, local disk growth and termination recovery on physical phones before allowing near-limit publishing. Check signed upgrades, Windows behavior, native WebViews, suspended devices, battery and real vaults. Hosted cost, performance and rollback evidence and independent review remain open.
