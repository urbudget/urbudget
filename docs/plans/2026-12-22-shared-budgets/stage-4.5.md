# Stage 4.5 shared-budget review

**Historical review.** Use the [integrated protocol and current checks](stage-4.5-integration.md) for Stage 5. The code links and results below refer to the original branch at `a62f74b4`, before the two implementations were combined.

Local commit `bae176d3` covers the ten reported failures. Keep public invitations and production rollout closed. Stage 5 needs a single invitation and device-verification flow across every host.

## What changed

| Reported failure | Where the rule lives | Local check |
| --- | --- | --- |
| Server records alone could release a key | The former `approval.rs` module binds the budget UID, account, local alias, grant, owner identity and each verified recipient key. Every new set of envelopes goes through that check, including restore. | A synthetic roster with an unknown accepted editor reaches validation both before promotion and after it. The owner reports attention and sends no prepare request. Unit tests vary the grant, UID lookup, account and key. |
| Month notes disappeared | [Field classification](../../../crates/urbudget-core/src/audience.rs) treats month notes as ledger content and keys month records by month. | An editor changes the note, the owner restarts, and all three accounts see the edit. |
| Sharing erased personal information | The local budget and its sync base retain personal fields. Checkpoints and changes use the same classification. [Download](../../../crates/urbudget-services/src/cloud/v2/read.rs) can also join a sealed local archive to a fresh copy. | SMS import IDs, connection IDs, source metadata, raw payees and assistant notes stay private. Matching identifiers and loan history remain part of the ledger. A nested credential stays local when the loan amount changes and records move. Removing a download and fetching it again preserves the owner's link and import IDs. |
| Restart or a stale window could bypass permissions | [The file gate](../../../crates/urbudget-core/src/gate.rs) requires a live host, matching account and key generation. SQLite enforces the role. Startup, direct exports and cached searches also check access. | Missing account file, missing debug vault, viewer edits, stale editor handles, cached search and register handles, guest backup and export attempts, withdrawal and rejoin. |
| An accepted upload could block all budgets after promotion | [The Worker](../../../web/src/sync-v2/repository.ts) stores the accepted version. Existing personal receipts retain their original shape. Rust accepts either version field and rejects disagreement. | Both a current client and the December build lose a committed personal upload reply before promotion. Each resumes private uploads after restart. |
| A guest without a paid plan could not set up sync | The account overview advertises guest setup when sharing is enabled. Desktop, iOS and Android use it. The Worker still checks sponsorship for paid operations. | Two synthetic unsubscribed accounts set up their own keys and receive different roles. |
| Losing the passphrase trapped the owner | A signed-in owner can trash a locked budget. Reset and account deletion require explicit confirmation bound to the current owned set, including roster and key epoch. Reset enrolls the verified owner's retained file as private. | Locked trash, confirmed reset, preservation of local import history, deletion, stale confirmation rejection and preservation of unrelated guest budgets. |
| December clients stopped syncing the account | [Feed compatibility](../../../web/src/sync-v2/index.ts) uses the old snapshot fallback for unfamiliar membership events. A shared owner head requires an app update. Guest aliases stay hidden. | A binary built from `58125b25` sees `update_app` for the shared budget and continues creating and editing private budgets. It cannot stay current on shared content. |
| Offline edits disappeared on removal | [Withdrawal](../../../crates/urbudget-services/src/cloud/v2/withdrawal.rs) freezes the old grant before advancing the cursor. A separate device vault key protects pending work. The original account must sign in and unlock to recover a new device-only copy from the library. | Offline edit, sync lock, removal, restart, unlock and recovery. The new copy has no remote ID. The removed edit never reaches a peer. The previous file stays out of generic orphan recovery. |
| Repeated saves slowed after five batches | [Live scheduling](../../../crates/urbudget-services/src/cloud/live.rs) limits fast-mode batching to 1.2 seconds and spaces sustained uploads by one second. Slow mode and server backoff still apply. | Twenty automatic saves on a 50,000-transaction budget, checking both readers and then checking the actual rows. |

## Evidence and limits

All accounts, devices and Worker storage were local test fixtures. The household driver runs separate Rust processes with SQLite and synthetic credentials. The host test suites are separate from this protocol exercise. The Tauri suite ran before the last nested-field filter. The subsequent Rust workspace, mobile runs and household checks include that filter.

| Suite | Result |
| --- | --- |
| Worker type check and tests | 534 passed |
| Delivery and state tests | 9 passed, historical review probe ran |
| Rust workspace, including native bridges | 2,215 passed, 8 ignored |
| Desktop UI and production frontend build | 1,808 passed, 1 skipped |
| Tauri on macOS, with local listener tests | 12 passed, 3 ignored |
| Android ARM64 debug build and JVM tests | 912 passed |
| iPhone 18 Pro simulator | 718 passed, 2 skipped |
| iPad A16 simulator | 718 passed, 2 skipped |

The three-account runs cover live notifications, shadow mode and HTTP repair. A separate five-process run includes a second owner device and the December client. Ownership transfer to a consenting subscriber retained the budget UID and excluded the previous owner's private fields.

The performance run used optimized first-party Rust packages in a debug harness, five adds and fifteen clears, and a 20 ms polling interval. Both peers had to advance their local database revision. The final assertions read every changed row. The measured p95 was 1,304 ms from edit start and 406 ms from the commit reply. These timings do not establish the Stage 4 rendered-screen targets on physical devices.

## How to repeat the household checks

Use the setup in [the implementation record](implementation.md). Keep the Worker local. For the mixed-client test, set `SYNC_QA_DECEMBER` to a debug `sync_qa` binary built from the December commit. The missing-vault scenario uses the local debug credential store.

```sh
node web/scripts/sync-v2-instances.mjs --sharing --live --sharing-size 50 --sharing-missing-vault
node web/scripts/sync-v2-instances.mjs --sharing --shadow --sharing-transfer
node web/scripts/sync-v2-instances.mjs --sharing --live-off --sharing-transition
node web/scripts/sync-v2-instances.mjs --sharing --live --sharing-size 50000 --measure-shared --samples 20
```

## Integration review before Stage 5

I reviewed the other branch through `bc3d8b54` and its in-progress local changes. The common field classification and effects work from `c90a50c5` is included. Opus's separate branch has a different Worker protocol and unfinished Rust integration at the time of review. Its account-encrypted personal records and invitation proof address two things this local candidate deliberately leaves explicit.

1. Verified contacts must come directly from the other unlocked device. Today the internal commands accept those contacts, and another owner device needs its own approval. Stage 5 should provide one user-visible verification flow. A service-supplied directory cannot be the trust source.
2. The personal archive here survives local redownload. A clean install or different device cannot fetch it. Integrate the account-encrypted personal records and trust decisions together, with tests for stale versions, interrupted writes, device replacement and revocation. Preserve the device-only boundary for recovery copies and raw exports.
3. Merge the Worker and client protocol as a unit. Retain old receipt shapes, exact confirmation for destructive actions, and sponsorship checks. Exercise transfer with other continuing members and confirm each device trusts the successor.
4. Run the combined candidate on Windows, Linux and physical Android and Apple devices. Verify visible update latency, background wakes, widgets, shortcuts, competing windows and native credential storage. Complete independent security review, migration and rollback rehearsals before enabling rollout.

A disconnected device learns of removal on its next successful contact. Previously received copies cannot be recalled. Recovery depends on the device retaining its local vault.
