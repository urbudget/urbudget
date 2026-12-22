# Real-time sync release review

20 December 2026 · [Original seven findings](2026-12-20-field-level-sync-review.md) · [Implementation results](2026-12-20-field-level-sync-results.md) · [Automatic merge policy](../../web/SYNC_V2.md#automatic-merge-policy)

**Hold the rollout.** All 16 original reproductions passed. The expanded tests found cases where every client reports success but an amount, account, split line or manually entered purchase disappears. A separate collision can prevent later saves from leaving one device. These failures also occur with live delivery disabled. Fix the shared merger for existing users before widening the rollout. The [checked-in configuration](../../web/wrangler.jsonc#L55) has live notifications and fast saves off. This review did not touch production.

## What held up

| Original fix | Current evidence | Verdict |
| --- | --- | --- |
| 1. Account moves and splits | Ordinary moves, identifiable reorders, and simple insertion or removal passed. Changing transfer endpoints, replacing a line, and reordering during insertion failed. | Partial |
| 2. Reconciliation | Classification retained reconciliation and a stale reconciliation did not follow a corrected amount. Two independently reconciled amounts exposed an order-dependent loss. Status conflicts missed a backup. | Partial |
| 3. Split transfer evidence | Correcting one receiving amount released the obsolete credit. Two distinct credits could still attach to one leg. New matches could also survive an ineligible date. | Partial |
| 4. Competing claims | Two transfers present at the common version survived. New transfers could block publication. Two new manual purchases could collapse to one. | Partial |
| 5. Future plans | Different effective months, removal, last-row deletion and concurrent edits passed. | Passed the cases run |
| 6. Bank text history | Individual source IDs survived restart and independent removal. The Android lifecycle test included a queued bank text. | Passed the cases run |
| 7. Older writers | A frozen pre-change writer preserved pending work through upgrade in both orders. The comparison used a development build, with no released binaries verified. | Local pass only |

## Reproduced findings

Amounts are in minor currency units. A and B start from one shared version. C is an independent reader. The last publication means the later write accepted by the server. These tests used synthetic accounts and statement rows.

### Critical · An independent edit can restore a stale amount

**Transfer endpoints** (`edits`, source and destination). A moves a −100 transfer from checking to a different source. B corrects it to −210. With A first, all clients keep −210 on the original account. With B first, all clients keep the new account at −100. Changing only the destination gave the same result. Both endpoints were valid and independent of the amount. The field descriptions contained only `accountId` or `transferAccountId` on A and only `amount` on B.

**Split membership** (`edits`, addremove, replace and resort). The parent was −100 with −60 food and −40 bills. A changed the first line to fuel. B kept its ID, replaced only the second line with a new −150 rent line and corrected the total to −210. Publishing A last restored the old −100 and bills. Publishing B last restored food. This failed even with explicit unique IDs on every line. Reordering while reclassifying the first line also lost edits when B added a third line. An insertion without the concurrent reorder worked.

The [transfer checks](../../crates/urbudget-core/src/sync_merge/edits.rs#L418) decline to merge a changed endpoint. [Equal-length alignment](../../crates/urbudget-core/src/sync_merge/edits.rs#L261) requires every old ID to survive. [Resizing](../../crates/urbudget-core/src/sync_merge/edits.rs#L369) pairs the unchanged-size side by position. These paths fall back to the [entire posting](../../crates/urbudget-core/src/sync_merge.rs#L177). All copies agreed after restarting C, with empty protocol 2 queues. Both orders failed with foreground listeners, with live disabled and under protocol 1.

Keep one balanced amount distribution. Apply independent valid endpoint changes and edits to surviving IDs before validation. Handle membership and order separately. Keep safeguards for genuinely incompatible transfers and ambiguous legacy lines. Assert both account balances and category totals in both orders.

### Critical · A bank claim can block publication or remove a manual entry

**Blocked writer** (`create`, `external`, `add`). Each writer saved its own transfer and matched the same OFX row. The later writer repeatedly returned `Two entries claim the same bank transaction.` Restart, unlock and another purchase left that purchase only on the blocked writer. Both publication orders failed. Active listeners also reported the error and timed out waiting for convergence. Protocol 1 reproduced the blockage. With just one pre-existing transfer, publishing a newly matched transfer or a bank-created entry first could block the existing transfer's match. Reversing that order succeeded.

**Missing purchase** (`newpurchase`). Both writers used `saveTransaction` to create separate purchases with different IDs, payees and memos. Each then explicitly matched its own purchase to the same row. Both orders finished with just the later purchase, one claim and an empty queue. The unrelated markers and the subsequent purchase all arrived. This loses one manual posting from the active register. Deduplicating two imports of one bank-created posting remains appropriate.

The [ownership repair](../../crates/urbudget-core/src/sync_merge/ledger_review.rs#L113) requires the displaced owner to exist in the shared version and on the pending writer. The [fallback](../../crates/urbudget-core/src/sync_merge/ledger_review.rs#L145) rejects transfers and [discards a whole standalone entry](../../crates/urbudget-core/src/sync_merge/ledger_review.rs#L181). Resolve the claim independently of the posting's age. Preserve manual transactions, transfer legs and independent evidence. Remove only the displaced claim and its inferred effects. Identify bank-created duplicates by their source identity. Verify one owner and automatic delivery of the next edit after restart.

### High · The merged register can hide a real bank row or forget a valid match

| Test | Reproduced result | Correction |
| --- | --- | --- |
| `dual` | One OFX statement contained two +100 credits with distinct FITIDs. A and B chose different credits for the same receiving split. Each local preview skipped just its chosen credit. C skipped both after restart, although the account held one +100 leg. The ordinary purchase control `dualcash` skipped just the winner. | Arbitrate competing claims per stable leg. Keep the other same-statement row available. Preserve genuine cross-source aliases and independent opposite legs. |
| `moveddate` | A matched the 10 October 2026 statement row. B moved the posting to 10 May 2025. B's local preview excluded that posting. Both orders left it cleared in 2025 and suppressed the 2026 row on reimport. | Retain the evidence needed to recheck eligibility against the final account, amount and date. Release an invalid new claim and its inferred clear. |
| `sameproof` | Two versions of the same FITID had different amounts. A corrected and matched −210. B matched the old −100. Both orders retained −210 and cleared status, but reimport offered the already matched −210 row again. | Evaluate the candidate proofs together before deleting an ID. Keep a valid proof for the surviving posting. |

The [importer](../../crates/urbudget-core/src/bank_import.rs#L1847) rejects two matches to one target in one import and [enforces a ten-day window](../../crates/urbudget-core/src/bank_import.rs#L1872). The [merger](../../crates/urbudget-core/src/sync_merge/edits.rs#L669) skips split legs when resolving competing FITIDs. Its [validity check](../../crates/urbudget-core/src/sync_merge/edits.rs#L683) checks the amount and can remove the common identifier based on either invalid candidate. The two-credit finding used the same file on both devices to distinguish it from supported cross-source aliases.

### High · Reconciliation evidence and recovery copies depend on the merge path

**Two reconciliations** (`recboth`). Both devices started with a cleared −100 posting. A corrected to −210 and reconciled the new balance. B reconciled the old balance. Both saved a reconciled transaction. Both orders retained −210. With A first the status regressed to cleared. With B first it stayed reconciled. [Proof selection](../../crates/urbudget-core/src/sync_merge/edits.rs#L212) prefers the pending proof when the status strings match. Check both proofs against the final posting. Keep reconciliation if a valid proof survives.

**Competing statuses** (`proofcopy`). A reconciled and B explicitly uncleared the same cleared posting. The later status won in both orders. I read the merging writer's listed SQLite and JSON backups. Neither order preserved the displaced server version there. The amount-conflict control (`amountcopy`) preserved it both ways. Other devices may still have copies. [Status selection](../../crates/urbudget-core/src/sync_merge/edits.rs#L207) chooses the pending value before the ordinary conflict path can flag the replacement. Both [protocol 1](../../crates/urbudget-services/src/cloud/sync.rs#L435) and [protocol 2](../../crates/urbudget-services/src/cloud/v2.rs#L2597) use that flag for recovery. Mark the loss before publishing, verify the copy, and test a failed backup followed by an automatic retry.

### Medium · Protocol 1 can show pending work after a successful download

In `nocollision --v1`, sequential edits reached every device and two more passes reported synced. A downloaded budget still had `pending=true` until restart. The library database contained an `initialize` job in the pending state. The same protocol 2 control finished cleanly. [Legacy download](../../crates/urbudget-services/src/cloud/sync.rs#L1204) adopts and saves the budget but omits [mark_available](../../crates/urbudget-core/src/budgets.rs#L1996). [Startup repair](../../crates/urbudget-services/src/library_api.rs#L15) eventually finishes it. Complete initialization after the verified save and test the status before restart. Desktop, Android and Apple all consume library pending state. This case converged and was distinct from the blocked writer above.

## Verification and limits

The Mac hosted three separate native service processes, each with its own SQLite store, and an isolated local Worker with D1 and R2. The scripts used the real edit, reconciliation, statement preview, apply, sync and restart paths. The device names are roles. These races did not run as three simultaneous physical apps.

I replayed 51 captured pairs of saved edits through the Rust merger in both orders with accurate, absent, empty and opposite-side field descriptions. All 408 calls agreed within each group of four. Of 102 ordered inputs, 88 returned valid budgets and 14 returned the duplicate-claim error. All 38 directly comparable final snapshots matched the three-client result exactly. The remaining traces included a later independent save or a blocked publication. Two additional sequential controls were excluded from the same-parent replays. [Field coverage](../../crates/urbudget-core/src/sync_changes.rs#L148) worked in these tests. The incorrect outcomes arose when [applying the changes](../../crates/urbudget-core/src/sync_merge.rs#L683).

| Scope | Latest local result |
| --- | --- |
| Rust | 1,964 passed, five timing tests ignored. All 19 field tests passed. The previous four statement-reader failures and the translation failure did not recur. |
| Worker and delivery | 466 tests passed, real Worker protocol check passed, ten approval and recovery scenarios passed. Nine delivery runs passed 80 checks, including live, disabled, shadow, both batch speeds, legacy migration, 900 edits and 50,000 transactions. |
| Compatibility | 13 selected scenarios passed, including FIELD-MERGE and FIELD-UPGRADE. The older executable was a frozen local pre-change build. |
| macOS desktop | The first run had 126 UI failures and five test type errors during parallel changes to test callers and mocks. The last run passed TypeScript, the production build, 1,850 UI tests and six Tauri tests. One opt-in typing benchmark was skipped. The 175 focused UI tests overlap the full suite. |
| iPhone and iPad | Each simulator reported 721 tests, two skipped workload checks and zero failures. |
| Android | 909 JVM tests passed on a forced rerun. Debug app and test APKs built. The dedicated emulator passed the lifecycle instrumentation test. |

The working tree changed during review. Hashes of the 19 sampled merger, storage, delivery and host files were stable. Disk exhaustion interrupted some initial builds and Worker runs. The affected checks were repeated with space available. No production environment, released client fleet, Windows or Linux host, or physical mobile background delivery was verified.

## Release gate

Keep conflict resolution automatic. Preserve independent postings. Use server acceptance order only for genuinely competing values or claims. Require the new cases in both publication orders with listeners and polling, assert final balances, duplicate previews, verified backups and empty queues after restart, then repeat against supported released clients. Run the [desktop CI matrix](../../.github/workflows/sync-v2.yml#L27) and physical-device suspend, reconnect and recovery checks on one pinned build before enabling live delivery.
