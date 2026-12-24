# Review of confirmed state and outgoing sync

**23 December 2026 · local review of `f7306b70`** · [Implementation proposal](stage-6.7.md) · [Stage 6.6 results](stage-6.6.md)

Changing the unit of confirmation is a **high correctness risk**. An incorrect cursor or writer can survive a restart, look correct in the register and only surface on the next Undo, rebase or downgrade. There is enough evidence to investigate simpler changes immediately. A file format change needs a separate decision.

## What one memo edit costs

I instrumented a temporary copy of the [Rust allocation fixture](../../../crates/urbudget-core/tests/register_memory.rs) outside the worktree. The table shows cumulative MiB requested from the Rust allocator during each call. Freed and reallocated memory counts again. Do not interpret the sum as resident memory, a phone memory requirement or a timing estimate.

| Call on an open budget | Private 500 | Private 50,000 | Shared 500 | Shared 50,000 |
| --- | ---: | ---: | ---: | ---: |
| First local memo save after incoming edits | 0.828 | 67.842 | 0.875 | 72.309 |
| Next local memo save after acceptance | 0.025 | 0.025 | 0.026 | 0.026 |
| Load one confirmed binding | 0.316 | 36.833 | 0.359 | 41.201 |
| Select the authored prefix and ID | 0.010 | 0.010 | 0.011 | 0.011 |
| Resolve and replay, including the personal record read when shared | 0.444 | 34.810 | 0.837 | 73.197 |
| Prepare and persist the upload | 0.045 | 2.348 | 0.046 | 2.349 |
| Read the prepared request | 0.016 | 0.016 | 0.017 | 0.017 |
| Accept the adjacent receipt | 0.652 | 51.356 | 0.697 | 55.821 |

The two local-save rows are separate events. The remaining rows show the second cycle. At 50,000 shared transactions, that cycle requested **172.6 MiB** in aggregate. The main costs were resolution, acceptance and loading the parent. Shrinking the 3.9 KB pending record further would do little for these calls.

**Control.** In a fresh run I explicitly wrote the same verified binding using `bind_sync` before the first save. This moved substantial work outside the measured edit. The first save fell to 16.51 MiB shared and 16.51 MiB private. A separate call to `edit_totals` on the same size fixture requested 16.48 MiB. This is consistent with two distinct costs, folding received changes into the binding and rebuilding invalidated totals. Preemptively rebinding would merely move the cost. Reading the shared personal record alone requested 3.79 MiB in this control.

### Reproducing the experiment

1. Use the Stage 6.6 core with the locked offline debug dependencies on macOS ARM64. Start a separate, single-threaded executable with the allocator and synthetic setup in `register_memory.rs`. Run `measure(rows, 1, shared)` for 500 and 50,000 rows, with and without sharing. Every tenth shared row including `t0` carries private source metadata. There are few historical writers in this fixture.
2. Receive two successive single-row memo pages at versions 2 and 3. Check the reopened binding against the saved projection. On the original open store send `saveTransaction` for `t0` and memo `after_receive`, month and reference month `2026-10`, no day. Keep the same store open. Sample differences in `BYTES` across `status → edit_steps → status`, `sync_binding`, `publication_prefix`, `resolve_upload` or `resolve_shared`, `prepare_publication → into_request`, `pending_request` and `acknowledge_upload`. Exclude printing from the intervals.
3. Use the fixture's one-byte placeholder payload and an effects manifest with the action ID and a matching synthetic proof. Check the reloaded request, supply the ordered ID at ordinal zero and an accepted receipt for version 4, then forget the terminal record and assert clean state. Repeat for memo `next` and version 5. Confirm the final binding contains the second memo. For the control, rebind the reopened version 3 before the first interval and count `own_record` separately.
4. The probe excludes the service scheduler, separate account slot, personal settlement and uploads, actual encoding, transport, native SQLite allocation and UI. The service can load the binding a second time. The probe cannot attribute the [previous owner RSS or latency regressions](stage-6.6.md#repeated-saves) to the sender. Those comparisons used status changes and additions. The owner was receiving.

I also reran the 41 Rust storage tests, the dedicated allocation test and nine Node delivery and state checks. All passed on the existing implementation. These checks establish a baseline. The proposed design has no runtime implementation yet.

## Findings by boundary

| Boundary | Current behavior and design consequence |
| --- | --- |
| Local edit | [Store](../../../crates/urbudget-core/src/store.rs) has single-posting paths. `write_locked` compacts the incoming suffix before authoring. `posting_change` can rebuild totals after [receive](../../../crates/urbudget-core/src/store/register.rs) cleared them. `commit_inner` clears the register cursor. A sender-only optimization misses the first edit after a download. |
| Routing | [Cloud service](../../../crates/urbudget-services/src/cloud/v2.rs) reads binding and personal record for a dirty budget, drops them, then `send_saved` reads them again under the store lock. The second read protects against changes. Replacing both with scheduling metadata would lose that protection. |
| Resolution | [Actions](../../../crates/urbudget-core/src/ordered_edits/actions.rs) clone the parent and writer map. [Effects](../../../crates/urbudget-core/src/ordered_edits/effects.rs) independently replay the page as a reader and check the resulting ledger and owners. The comparison protects against omissions, invalid intermediate states and shared projection mistakes. |
| Limits | [Publisher](../../../crates/urbudget-services/src/cloud/v2/publish.rs) counts a serialized recovery image even for tiny pages. Near the limit it constructs the compressed image. Without an upper bound, accepting a small edit could leave a budget that cannot be checkpointed. |
| Journal | [Version 1](../../../crates/urbudget-core/src/sync_storage/journal.rs) pins the raw binding and the ordered authored prefix. It rejects a pending received suffix. Retrying allocates little but still reads the parent. Reinterpreting this format would strand existing pending operations. |
| Receipt | [Acknowledgement](../../../crates/urbudget-core/src/sync_storage.rs) reloads the parent, restores the frozen result, verifies outcomes, retires the covered prefix and writes a complete binding. A nonadjacent receipt preserves the earlier base and requires catch-up. |
| Rollback | [Received history](../../../crates/urbudget-core/src/sync_storage/suffix.rs) requires consecutive local revisions, uses a compatibility marker in `sync_catchup`, clears dirty on append and blocks old inserts into `sync_authored`. A sender may acknowledge revision 21 while the visible budget is already at 23. Directly calling the receive append function would violate its assumptions. |
| Hidden consumers | [Library](../../../crates/urbudget-core/src/budgets.rs) has separate read-only connections for delivery, lifecycle review, binding activation and managed-file recovery. Recovery reads raw binding JSON for a quarantine hint. [State diagnostics](../../../web/scripts/sync-v2-state.mjs) inspect the tables directly. All must distinguish the checkpoint from the latest confirmed version. |

## Failure modes worth stopping for

| Priority | Failure | Test that must catch it |
| --- | --- | --- |
| Critical | An acknowledgement promotes a later unsent value and clears dirty. | Freeze memo A at revision 21, save B at 22, lose the reply and reopen. Confirmed must be A, visible B, queued only B. Rejecting A instead leaves both queued. |
| Critical | A stale cache signs off on a changed parent, grant, installation or personal record. | Change and reverse a value from another connection, rotate the grant, then try to freeze with the old proof. No operation or slot may be allocated. |
| Critical | A shared update exposes personal fields or loses an owner's import history. | Compare the recipient's decoded page, visible writers, private record and owner's reconstructed local rows separately. Repeat after removal and lost keys. |
| Critical | An older writer advances from the checkpoint while newer local confirmations exist. | Run a previous binary already holding a connection during adoption, then cold-open it on a copy. Verify both cannot post, edit, move the sequence or retire the queue against a stale base. |
| High | Equal text produces no row diff and silently loses the last writer. | Two devices set the same memo. The earlier device's Undo must respect the later writer, including after restart and compaction. |
| High | A missing server version becomes invisible behind a local marker. | Accept a nonadjacent version, interrupt catch-up, reopen and verify the original parent and gap evidence before merging intervening edits. |
| High | A locally small edit crosses a whole-budget limit. | Compare the exact legacy decision at plaintext, packed size, framing, escaping, row and split boundaries. A rejected page must leave all edits recoverable. |
| High | A cache speeds up publication while raising long-session memory or stalling the next save. | Count cache construction, steady-state cost, direction changes, full checkpoints, restart, foreground latency, disk growth and process peaks separately on owner and editor. |

## Design choices

| Approach | Benefit | Cost and decision |
| --- | --- | --- |
| Reduce duplicate reads and reuse proven summaries | Preserves every stored and wire representation. Useful even if the larger project stops. | Do this first after profiling the full service. It leaves whole-ledger replay and receipt writes. |
| Use the current open ledger as the confirmed base | Avoids an extra copy. | Reject. A projection can contain later saves, drafts or data visible only to one person. Reversing the latest UI edits cannot reliably recover the accepted parent. |
| Extend the clean receive log in place | Reuses existing code. | Reject silent reuse. Previously released readers attach different meaning to the marker, revision and dirty bit. Reuse the verifier and patch operations behind an explicit local format boundary. |
| One checkpoint plus a bounded sequence of confirmed changes | Keeps full reconstruction and periodic compaction. Acknowledging a small change can append a small record. | Preferred **only if** the no-format work leaves material measured costs. Requires migration, recovery, rollback and a proof that journal verification stays cheap. |
| Fully normalized mirror of every confirmed row and writer | Direct indexed cold access. | Defer. It introduces a second long-lived row representation, order and deletion maintenance, full migration and storage growth. Reconsider if real workloads are mostly cold or regularly exhaust the bounded sequence. |

The hardest risk is allowing an incomplete or stale view to authorize a write. The proposed fast path is opt-in by capability, always checked against an exact parent and limited initially to a single existing private memo. The existing engine remains the reference and handles every broader operation.
