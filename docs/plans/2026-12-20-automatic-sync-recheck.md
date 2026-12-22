# Real-time sync release review

20 December 2026 · Working tree based on `fd2641fd` · [Previous review](2026-12-20-automatic-sync-preflight.md) · [Current policy](../../web/SYNC_V2.md#automatic-merge-policy)

**Hold the rollout.** A clear-only edit reversed an already accepted amount correction. All three clients reported success, cleared their outgoing queues and kept the wrong amount through restart of the receiving client. Other valid combinations can leave a budget unable to send later purchases. These failures concern the shared merge and delivery code. Turning off notifications alone cannot correct them.

The [repository flags](../../web/wrangler.jsonc#L55) remain off. I used isolated local accounts, separate SQLite stores, the current Rust clients, local workerd with D1, R2 and live sockets, and one locally built older client for a compatibility check. I made no deployed configuration query or change. All amounts below are minor units. A and B are service processes, C is an independent reader. The [desktop](../../desktop/src/cloud.ts#L263), [Android](../../android/app/src/main/java/app/urbudget/nativeapp/NativeServices.kt#L146) and [Apple](../../ios/UrBudget/Core/SyncCoordinator.swift#L230) adapters all call this shared implementation.

## Results for the four previous fixes

| Original case | Fresh result | Remaining exposure |
| --- | --- | --- |
| A failed merge replaced a whole budget | Both orders retained the deleted expense, new repayment and two independent purchases. The funded card test preserved the 500 assignment. | A smaller group can still overwrite unrelated fields. Some valid competing changes block the entire budget. See 1–4. |
| Unlock acknowledged a receipt through a second SQLite connection | Passed after loading the budget before unlock, with and without restart and throttling. A real editor checkpoint survived. I found no recurrence of the stale connection bug. | A queued deletion can refuse unlock for a separate reason. See 5. |
| A peer wake bypassed batching | All 18 alternating edits arrived at each speed. The first prepare occurred at 476 ms and 2,027 ms respectively. | A new save can repeatedly prevent a due upload from starting. See 6. |
| Backoff prevented recovery of an accepted receipt | A lost successful response cleared through one receipt read and zero new prepares. The newer peer purchase arrived during backoff. | Unsent merge and lifecycle work still enters delivery as if its outcome were unknown. See 5. |

## 1. Critical · Clearing a purchase can undo an amount correction

Start with a −100 uncleared purchase. A uses the register's [bulk status operation](../../crates/urbudget-core/src/workflows.rs#L873) to mark it cleared. A supplies no amount, category or split. B corrects the amount and its only split to −210 and adds an independent purchase. Hold the first writer's commit until both have saved, then release it. The real listeners do all subsequent work.

| Publication order | Final amount | Final status | Effect |
| --- | ---: | --- | --- |
| B then A | −100 | Cleared | The register balance is 110 too high relative to the correction. |
| A then B | −210 | Uncleared | The clearing action disappeared. |

All clients returned `ok` with no pending changes. C retained the same result after restart. In another test a category change raced a bank match. One order discarded the new category. The other kept the bank identifier but removed clearing, and a fresh statement preview skipped the row as a duplicate.

The [transaction definition](../../crates/urbudget-core/src/sync_merge.rs#L176) puts amount, accounts, splits and both statuses in a single comparison. The [field merger](../../crates/urbudget-core/src/sync_merge.rs#L688) passes the whole group to [automatic selection](../../crates/urbudget-core/src/sync_merge.rs#L417). A stale amount that the user never edited therefore becomes part of the winning change. An available backup does not fix the active ledger.

**Release test** — Preserve an uncontested correction in both orders. Merge ordinary clearing by stable account leg when compatible. Keep the amount and split total together. Where a changed amount invalidates bank or reconciliation evidence, resolve that evidence explicitly in code. A status-only edit must never reinstate the earlier amount. Test the balance, cleared total and duplicate preview as well as transaction IDs.

## 2. High · Opposite bank matches on one transfer overwrite each other

Start with one uncleared −100 transfer from checking to savings. A matches the checking debit in an OFX preview. B matches the savings credit using a different bank identifier. Each side clears only its own leg. In both orders only the later writer's status and account match survived. The missing side's next statement preview offered a match again. I reproduced this over live sockets, and in controlled passes with delivery disabled. I did not observe a second transfer being posted automatically.

The [bank importer](../../crates/urbudget-core/src/bank_import.rs#L2003) records per-account matches, row keys and identifiers. The generic merger compares each complete metadata field, alongside the combined statuses in finding 1. Preserve evidence by account and bank-row identity, including explicit removals relative to the common ancestor. Require two cleared legs, both source IDs, one transfer and two duplicate previews after restart.

## 3. High · Competing matches can block every later purchase in a budget

Two existing purchases have the same date and amount. The real OFX preview offers both. A matches the bank row to one purchase, B to the other. I also tried matching versus importing as new. **All four order and action combinations stalled.** The second publisher repeatedly returned `Two entries claim the same bank transaction.` Restart, unlock and another unrelated purchase did not repair it. The later purchase stayed local. The peers kept the first version. The original local data remained available.

The [bank claim check](../../crates/urbudget-core/src/sync_merge/ledger_review.rs#L108) rejects any existing owner before automatic selection. [Invalid combinations](../../crates/urbudget-core/src/sync_merge.rs#L1964) now stay unpublished. Retrying the same inputs cannot change that result.

**Release test** — Resolve the ownership of the exact imported row independently from the original purchases. Preserve both separately entered purchases. Keep one owner of the row, undo only the losing match's effects and retain unrelated edits. Exercise both orders, restart, a third reader, reimport and the next ordinary purchase. Amount and date alone are insufficient grounds to collapse transactions.

## 4. High · Reimbursement repair covers a missing purchase but can still stall

A links an existing +50 deposit to a −100 purchase. B assigns the deposit to a different category. When A publishes first, B repeatedly receives `That isn't a reimbursement for this transaction.` With B first the reimbursement wins and the peers converge. In a second case A records a new reimbursement and B changes the original purchase to an inflow. **Both orders stall.** These tests used successful `edit_budget` commands, including separate purchases on both devices. The problem reproduced with listeners alone and persisted across restart in the controlled runs.

The [repair](../../crates/urbudget-core/src/sync_merge/dependencies.rs#L145) considers only surviving new links whose parent is absent. The [final check](../../crates/urbudget-core/src/financial.rs#L46) requires an active reimbursement whenever either side introduced it and its deposit ID still exists. A superseded link and a surviving link to an ineligible parent are different cases.

**Release test** — Reconcile the relationship and the original spending as a unit. Respect the winning classification for an existing deposit, preserve real cash postings and ensure an invalid link cannot manufacture free income. Check both orders, subsequent unrelated edits and a later intentional deletion without restoring the whole-budget fallback.

## 5. High · A throttle can block unlock or delay incoming data

These are controlled boundary cases. The synthetic account's current hourly prepare counter was set to 1,201 in disposable D1. No production limit was exercised.

**Queued deletion** — With two budgets, trash one while blocked. Lock the client, restart and unlock with the correct key. Two attempts returned `rate_limited`. In a fresh window the deletion completed, but the client stayed locked. A peer's new purchase in the other budget arrived only after another unlock. I also saw the refusal with live delivery disabled.

[Lifecycle operations](../../crates/urbudget-services/src/cloud/v2.rs#L2941) have no local budget ID in their delivery slot. The [unlock exception](../../crates/urbudget-services/src/cloud/v2.rs#L1206) requires that ID. The [lifecycle error path](../../crates/urbudget-services/src/cloud/v2.rs#L2971) also presents the expected wait as an error. Determine whether the operation really changes the key from its kind. A pending budget action should leave unlocking and unrelated downloads available. Keep verification of key setup and reset intact.

**Unsent merge** — B published a first purchase and prepared a second before the limit. I held B's second commit. A had an independent edit. A downloaded and merged B's first purchase during the blocked window. A's next pass queried a receipt for an operation that had never sent a prepare and returned `attention`. I released B's commit. C downloaded the second purchase. A advanced its feed cursor but lacked the purchase across three passes and a restart. All four edits converged after the window changed.

The [merge](../../crates/urbudget-services/src/cloud/v2.rs#L2648) creates an immutable intent before the [send guard](../../crates/urbudget-services/src/cloud/v2.rs#L2232) checks the limit. [Crash recovery](../../crates/urbudget-services/src/cloud/v2.rs#L3100) promotes it to an account delivery slot on the next pass. [The budget then waits](../../crates/urbudget-services/src/cloud/v2.rs#L2378) as if a request had reached the server. Keep never-sent, locally merged work dirty and eligible for another merge. Reserve uncertain delivery recovery for a request that could actually have been sent. Confirm the newer download lands before expiry with zero fresh prepares.

## 6. Medium · Continuous edits can indefinitely defer a due batch

The writer made a saved transaction roughly every 310 ms. The proxy added delay only to that writer's bootstrap request. Three actual sync listeners ran. There were no manual sync passes during measurement.

| Mode | Additional delay | Saves | Upload prepares before idle | Entries visible on peer before idle | All delivered by |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fast | None | 43 | 3 | 39 | 13.67 s |
| Fast | 520 ms | 43 | 0 | 0 | 14.23 s |
| Normal | 530 ms | 105 | 0 | 0 | 35.76 s |

In the delayed fast case the sender started three passes while edits continued. In normal mode two 15-second deadlines passed without any prepare. All edits eventually arrived when the writer paused. This is a freshness problem under continuous input. It does not establish typical device latency.

[Batch start](../../crates/urbudget-services/src/cloud/live.rs#L109) consumes the due timer and counts a publication before network reads. A new commit creates a timer, so the [send guard](../../crates/urbudget-services/src/cloud/v2.rs#L2241) or [merge guard](../../crates/urbudget-services/src/cloud/v2.rs#L2598) skips the already due work. This can repeat for every pass. Retain a due generation until it is actually sealed or superseded safely. Keep a separate deadline for later commits. Test progress while saves are still arriving and retain the existing peer-wake checks.

## Mixed-version rollout constraint

Two current clients and the QA client built from `desktop-v1.0.20` at `6353eee2` edited the same memo and added distinct purchases. With the older writer first, a current writer merged and all three converged. With the current writer first, the older client returned `conflict` with a review object on three passes. Its extra purchase remained local. The tag's `crates/urbudget-services/src/cloud/v2.rs` lines 2486–2489 still call the older interactive merger.

This is a version compatibility limit. Enabling live delivery cannot change the merge code in installed binaries. Validate a rollout cohort where every active writer supports automatic merging and test the upgrade of a client with outstanding edits. Keep a path for older installations to finish uploading their saved work safely.

## Scope and verification

| Check | Result |
| --- | --- |
| Rust | 13 live merge tests and 83 cloud service tests passed. |
| Worker | Type-check and 466 tests passed. |
| macOS desktop | Type-check, 168 selected UI tests and six Tauri library tests passed. |
| iPhone and iPad simulators | Each executed 729 tests, three skipped and zero failures. |
| Android | 918 JVM tests passed, one skipped. Both debug architectures built. Foreground, locked and background worker instrumentation passed on a fresh emulator. |
| Standard three-client suites | 8 preflight checks per flag mode, 14 live, 2 per pacing mode, 2 shadow, 2 disabled, 2 legacy and 35 stress checks passed. Counts include repeated setup. The stress run included 900 independent edits and 50,000 transactions. |

The standard suites prove the specific paths they exercise. The new races used the real shared Rust clients with synthetic financial data. They did not drive three physical user interfaces. The conflict tests used the normal save, register, OFX preview, import and reimbursement commands. I checked original intent, individual fields, follow-up purchases and fresh previews in addition to convergence.

**Before activation** — Turn the reproductions into permanent tests on the [desktop matrix](../../.github/workflows/sync-v2.yml). Run native Windows and Linux tests and physical app-to-app checks on mobile. Validate visible balances, background return, account changes, lease expiry and reconnect in staging. Neither production nor staging was contacted. Prior Windows and Linux cross-target checks are compile coverage only. Keep live delivery and fast saves off until the correctness and compatibility checks pass.
