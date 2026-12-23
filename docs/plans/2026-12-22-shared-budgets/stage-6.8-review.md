# Stage 6.8 follow-up review

23 December 2026 · Local qualification in `codex/shared-budgets-unified`

**Keep file conversion disabled.** The [6.8 implementation](stage-6.8.md) landed first in `f574d463`. I then integrated the local revision covered by the two reviews, `680ee6b1`, into this worktree in `1b4b6afa`. That revision contains the device rollout, recovery-code and approval work. Testing the older branch alone would have missed those interactions. The changes below were made on the integrated branch. The local merge retained the reviewed rollout configuration. Nothing was deployed or distributed. All services and test data stayed local.

The inputs were the supplied *Sync and Rust engine rework since production* review and its companion *Sync v2, Shared Budgets & Rust Engine Review* from 23 December. The identifiers below refer to those reports. Recommendations to remove formats, add telemetry or start a rollout require a separate decision. Ordinary installs still use their existing files and publisher. Only the isolated trial uses the new history writer, with a complete reference comparison on every eligible publication.

## Ordinary sync and recovery

| Review | Decision and invariant |
| --- | --- |
| A stuck budget | Before subtracting acknowledged IDs during a rebase, replay pending work against the original parent and writers. On a saved-state mismatch during upload or receive, recheck the identity, revision and pending delivery under the catalog and store locks. Keep the original file, pending work and drafts in recovery. The library can fetch the cloud head separately. The person can recover the local variant as a copy without resetting the account. No guessed repair is uploaded. An outstanding delivery must be resolved first. |
| Reconciled edits | Review and submission use the same prepared patch, inverse, action and generated identities. Reuse requires the same token, enrollment, steps and approval. The existing date, permission and revision checks still apply. A different command cannot spend the approval. The tests cover synced and local amounts, transfers and stale approvals. |
| R1 | Send the selected account's existing installation on its first bootstrap. Count installations by identity even when names match. A recent older installation holds the account. A returning installation after promotion retains its edits until upgrade. |
| C1, C5 | A whole encrypted checkpoint must name the predecessor of the content version, including the cursor adjustment for Trash. A future effects format asks for an update. A malformed page still fails validation. |
| C2, C3 | After resolving a prepared request that had no delivery slot, refresh the catalog before processing more budgets. With a replaced installation, only retire work proved unreserved for that prior installation under an account lock. Retain dirty edits. Resume cleanup of completed records on another pass. |
| C4 | Bound small-record serialization and initial buffer allocation, avoid a second host copy of the large placeholder, move the delivery payload into transport and extract the inflight budget once per slot. The older JSON representation still consumes significant space. The near-limit checks establish recoverability. Peak memory on a phone remains unqualified. |
| C8 | Install the personal record and learned field names in the same SQLite transaction as the received budget. A forced failure rolls back both. Personal paging must advance through valid cell names. A concurrent personal note no longer invalidates a content fetch. Changes to the resource, access, key or object still invalidate it. |
| E7 | Use one library-before-store critical section for conditional closure, persistent selection and editor invalidation. A delayed withdrawal or recovery for A cannot close B after a switch. A failed precondition leaves the selection intact. This also covers eviction and local deletion. |

## Households and the server

| Review | Decision and invariant |
| --- | --- |
| S1 | Reject a trust record older than the highest authenticated version already seen for the budget, including across an unfamiliar share after handover. Keep a numeric version floor across deletion and rejoin. Account and budget deletion remove it. A new device still needs an authentic first record. There is no independent global history service. |
| S2, S3 | Personal field provenance takes precedence over a field name learned from another member, including nested fields and older persisted views. The trial checks the raw saved view before eligibility. The shared schema explicitly includes target snoozes. |
| S4 | A claimed invitation permits one bounded trust cell until admission. An abandoned claim releases the personal rows when no reader or other claim owns them. Successful acceptance installs the reader first. This closes the pre-admission storage path. General member quotas are separate. |
| S5 | Offer restore only from a device with a usable copy. Recheck that copy, identity, version and newer-format classification at submission. Drop stale consent when the unreadable version changes. A save from a newer app retains its update guidance. |
| S6 | Updated guests keep the original invitation proof and add a second proof binding the response time to the invitation and recipient. The server still checks the deadline. An updated owner who reconnects late can verify an in-window response. The dated proof relies on the guest clock and server time check. It is not an independent timestamp. An expired undated response still fails closed. |
| S7 | An expired plan holds ordinary owner uploads. Editors see the owner's renewal requirement. Both devices keep their changes and converge after renewal. Required key maintenance remains available. |
| C6, C7 | A failing purge rolls back its own batch and later maintenance continues. Obsolete action receipts and their edits follow the budget incarnation, including shared keys. An injected failure preserved both kinds of receipts, allowed other purges, and released the retained receipts on retry. |
| L2 | Check the full session, recipient, installation, generation and catalog epoch of every live connection in one query per room. Match by attachment position. Queue optional notification work according to each recipient's eligibility, including when the writer is outside the live cohort. HTTP catch-up remains authoritative. |

[Migration 0031](../../../web/migrations/0031_sharing_lifetime.sql) follows 0030. Rehearse it on an isolated copy before enabling admissions. The [rollout guide](../../../web/SYNC_V2.md#deployment-boundary) and [rollback procedure](../../../RELEASING.md) distinguish a private rollout from an installation with existing shared budgets. Preserve a compatible server, receipt history, withdrawals and key maintenance once sharing begins.

## Local evidence

| Area | Result |
| --- | --- |
| macOS and desktop | Rust workspace 2,326 passed, 16 ignored. Tauri 12 passed, three ignored. Desktop UI 1,838 passed, one skipped. A timing-sensitive preview test failed under concurrent builds and passed on the full two-worker rerun. |
| Linux and Windows | A network-disabled Linux container ran 1,848 library tests with ten ignored across core, services with the trial and transport. Windows MSVC and Linux x86-64 core cross-checks passed. Windows runtime behavior remains untested. |
| Mobile | Each of the iPhone and iPad simulators executed 732 tests, three skipped, zero failures. Both passed a household exchange. Android ran 927 JVM tests and the ARM64 emulator sync scenario. The iOS ARM and Android x86-64 adapters compiled. |
| Local Worker and Rust devices | All 133 structural, action, ordered-edit, execution, decision and atomic checks passed. All eight tagged-client upgrade cases and 12 account recovery and approval cases passed. The four delivery modes each passed 26 household cases, plus the rollback rehearsal. There were 26 further baseline and preflight checks. |
| History and recovery | Ten trial scenarios passed with the 6.7E peer including 26 forced process exits. Owner and editor also passed at 50,000 transactions. Three separate scenarios exercised a discrepancy at upload, a discrepancy at receive and plan expiration followed by renewal. Restore checks on fresh owner devices and stale confirmations passed for page and whole saves in all four modes. |
| Workloads | Two mixed 50,000-row workloads passed. The Worker stored and replayed 52,428,799 and 52,428,800 bytes. Both the previous-peer and current-peer upload rehearsals recovered after a lost response with about 52.2 MB of ciphertext and a single accepted commit. |

The original upgrade fixtures assumed unconditional activation. With `updated`, an active December installation correctly kept the account on the old format. The revised fixtures simulate a genuinely absent device by aging only its last-seen timestamp, then check its return. The approval suite tests a recent installation and its first upgraded bootstrap separately. The unconditional activation rehearsal also passed.

Two concurrent live runs returned a generic server error while setting up a guest. The tagged upgrade rehearsal changed a timestamp through a separate Wrangler process while the Worker was serving concurrent test clients. The plan-expiry test used the same technique. Both now use the runner's exclusive fixture phase. This removes concurrent external SQLite writes without serializing multi-client sync or retrying failed assertions. After isolating these fixture writes, two independent, concurrent 26-case live runs passed. The errors did not reveal a specific database exception, so the original cause remains unconfirmed.

The web type check and 556 tests passed, including validation of 32 live attachments in a single query and dispatch to a live recipient from outside the cohort. The final ordinary Rust build passed three 20-sample rendered runs at 50,000 rows before the last Worker optimization. The end-to-end 95th percentiles were 880 ms for an existing edit, 981 ms for a new entry and 1,039 ms with eight accounts. With the final Worker, the eight-account test passed again at 1,164 ms while other qualification jobs ran. These are loopback browser timings on this Mac. Load varied between runs, so the numbers do not establish a speedup from batching. The trial still carries the reference comparison.

## Repeating the review cases

Use the local binaries from the [trial instructions](stage-6.8.md#reproduction) and point the older-client variables at independently built local executables. Leave `URBUDGET_QA_URL` unset.

```sh
export SYNC_QA_LOCAL_BINARY="$PWD/crates/target/debug/examples/sync_qa"
export SYNC_QA_HISTORY="$PWD/crates/target/history-qa/debug/examples/sync_qa"
export SYNC_QA_PREVIOUS="$PREVIOUS"
SYNC_QA_RECOVERY=1 SYNC_QA_ONLY="projection recovery" \
  node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture
SYNC_QA_ONLY="a save nobody can open" \
  node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture
URBUDGET_OLD_QA="$SYNC_QA_TAGGED" node web/scripts/sync-v2-approval.mjs
node web/scripts/sync-v2-checks.mjs --old "$SYNC_QA_TAGGED" \
  --only PAUSE,WIRE,LEGACY-NINE,FACTS,FACTS-REBASE,FACTS-UPGRADE,FIELD-MERGE,FIELD-UPGRADE
```

See [Sync continuity](sync-continuity.md) for subsequent work on L1, E6 and the client parts of C8.

## Remaining decisions

* Keep the history writer isolated. Measure allocations and disk use without the reference implementation. Rehearse file backup, interrupted conversion, downgrade refusal, disk exhaustion and power loss separately. The existing crash tests exercise process exits. Retain legacy readers and journals until their compatibility requirements are settled.
* Before enabling live updates, define the handling of stale authorization and scope errors, reconnect pacing and control notifications (L1). The reported missed stop signal was unconfirmed. Tokio documents that a created `Notified` observes a subsequent `notify_waiters` even before its first poll.
* Keep deliberate equal-value saves until the product specifies when they can lose their ordering and Undo semantics (E5). Audit cross-process cache freshness, async assistant continuations and remaining runtime hygiene separately (E6, remainder of E7, E10). Outstanding C8 work includes transport interruption classification, vaultless withdrawal handling, legacy-key adoption and deferred delivery ordering.
* No additional behavior change was justified for R2 or E1–E4, E8 and E9 from the evidence in the two reviews. The reconciled save mismatch above is a separate defect. Native Windows recovery and restoration of historical backup variants still need direct verification.
* Run long physical-device sessions with loss of connectivity, suspension and storage pressure. Test deployed rate limits and a populated migration rehearsal in a separately authorized environment before rollout. No remote verification was attempted.
