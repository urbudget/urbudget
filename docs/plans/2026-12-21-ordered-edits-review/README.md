# Ordered edits release review

21 December 2026 · Working tree based on `fd2641fd` · [Previous findings](../2026-12-21-automatic-sync-redesign-review.md) · [Agreed behavior](../2026-12-21-ordered-edits.md#rules-that-carry-financial-meaning) · [Executable cases](run.mjs)

**Hold production rollout.** All six original examples passed. The expanded review found a way to block a budget indefinitely under retries and five ways to lose meaningful edits from the synced result. In the latter cases the devices agree, the pending indicators clear and the next refresh will show the same incorrect result. This review audited the final budget and queue state. A recovery copy may still contain a displaced value.

These defects also occur over HTTP with live notifications disabled. A faster connection reduces the time available for conflicting work. It cannot fix what happens after two devices have already edited the same starting version. Existing users who sync through polling can encounter the same behavior.

## What happened to the six original fixes

| Previous finding | Original case on this build | Wider coverage |
| --- | --- | --- |
| 1. Transfer destination versus amount on a different line | Both orders preserved the $26 expense and $4 transfer to House. The register and three account balances were correct. | Source and destination moving to the same account can stall the queue. Changing membership still loses independent money edits. |
| 2. Older split expansion versus category | Both orders retained Coffee and the three lines totaling $30. Identified controls passed. | A newly created single line and older identical lines can still lose independent edits. |
| 3. Two bank IDs on one purchase with a competing match | Both orders retained two distinct claims and delivered the next purchase after restart. | Both IDs were recognized as duplicates when imported again on each of three devices. This specific failure appears fixed. |
| 4. Invalid competitor during upload retry | Direct and retried publication retained X's match and inferred clear after Y was corrected. | Two unpublished saves on the competing device can still evict the valid match. |
| 5. Move after different clearing and memo histories | All three purchases moved to Savings as uncleared. | Equivalent moves to the same destination can overwrite an explicit clear on that destination. |
| 6. Duplicate or accumulating full backups | One pre-upgrade backup remained after eight updates. | Extended to 24 additional clean updates with default retention and a cap of five. Both followers retained exactly one readable revision-1 backup. SQLite quick checks passed. |

The original [storage check](../../../web/scripts/sync-v2-ordered.mjs#L340) prints the later count but only asserts uniqueness at upgrade. [RETENTION](run.mjs#L494) asserts the final count, original revision and database integrity as well. This covers the tested upgrade and ordinary receive traffic. Conflict recovery, restore and deliberately created backups have different retention requirements.

## Release blockers

Amounts below are in USD. A or B at the end of a test name identifies which device published first. All transactions and accounts are synthetic.

### 1. P1 · A split transfer can block later purchases even after the user corrects it

[ENDA and ENDB](run.mjs#L121) start with $6 of Food and a $4 transfer from Checking to Savings. A moves the source to House. B changes the transfer destination to House. Each save is valid. Combining them would create a transfer from House to itself.

In both orders the second publisher reports “A split transfer must connect two different accounts.” After another purchase, a process restart and three rounds of sync, the observer still lacks the new purchase. Protocol 2 shows the second publisher as pending. Protocol 1 returns a false [library pending flag](../../../crates/urbudget-core/src/budgets.rs#L2699) even though the clients disagree and sync reports the error. In [REPAIR](run.mjs#L390), B also restores the destination to Savings before retrying. The local transaction is valid, yet revisions 2, 3 and 4 remain queued at the retry and the same error recurs.

[Endpoint resolution](../../../crates/urbudget-core/src/sync_merge/edits.rs#L417) requires an unsplit transfer. [Validation](../../../crates/urbudget-core/src/domain.rs#L349) rejects the combined split. [Replay](../../../crates/urbudget-core/src/sync_merge/ordered.rs#L35) exits at the first invalid intermediate result and never reaches the later correction.

**Required behavior.** Resolve the source and affected destinations as a valid set, preserving every unrelated line and field. Use the later valid move for conflicting endpoints, retain the displaced pair for recovery and verify that the next purchase arrives without prompting. Keep the self-transfer validation.

### 2. P1 · Turning a purchase into a split can silently reverse another edit

[SINGLEA and SINGLEB](run.mjs#L310) start with $10 of Food. A changes Food to Coffee. B keeps that $10 line and adds $2.50 of Dining. The expected result is $12.50 of Coffee and Dining. Publishing A first leaves $12.50 of Food and Dining. Publishing B first leaves just $10 of Coffee. All three clients report no pending work.

[FRESH](run.mjs#L420) reproduces the category loss on a transaction created with the normal save command **after enrollment**. [TWINSA and TWINSB](run.mjs#L167) reproduce the same failure pattern with two identical older $5 lines.

[ID assignment](../../../crates/urbudget-core/src/split_identity.rs#L236) skips ordinary one-line purchases. [Historical matching](../../../crates/urbudget-core/src/split_identity.rs#L186) cannot always distinguish twins. When correspondence fails and lengths differ, [the distribution code](../../../crates/urbudget-core/src/sync_merge/edits.rs#L473) falls back to [copying the whole amount and split list](../../../crates/urbudget-core/src/sync_merge/edits.rs#L590).

**Required behavior.** Assign permanent line identities before branches diverge, including one-line purchases, and share one identity mapping for older data. A category edit must be incapable of replacing the list of lines.

### 3. P1 · Identified lines still lose money when another device adds a line

[ADDA and ADDB](run.mjs#L146) start with identified $6 and $4 lines. A corrects $6 to $16. B adds a separate $1 line. The result is $11 or $20 depending on order. The expected total is $21. In [INSERT](run.mjs#L443), A adds $1 and B adds $2.50. Their new line IDs are different. Only B's insertion survives, leaving $12.50 instead of $13.50.

[The independence test](../../../crates/urbudget-core/src/sync_merge/edits.rs#L338) requires both branches to have the ancestor's exact key set. A membership change disqualifies independent amount edits. The later set of lines wins even where the edits address distinct IDs.

**Interpretation.** These saves provide the total required by the transaction format. The tests treat it as derived from the individual signed lines, as specified by the [amount rule](../2026-12-21-ordered-edits.md#rules-that-carry-financial-meaning). Neither writer redistributed existing amounts to reach a chosen fixed total. If the product supports such a redistribution, it needs an explicit atomic operation. For these cases, combine inserts and corrections by ID, then compute the total.

### 4. P1 · A withdrawn bank claim can evict the only valid match

[MATCHamount and MATCHmove](run.mjs#L223) start with two manually entered $10 purchases. A matches bank row R to X. B independently matches R to Y and, before publishing, corrects Y to $99 or moves it to House. B's local Y no longer claims R. A publishes first.

After sync, X and Y both remain in the ledger. Both are uncleared and neither owns R. On the third device a new import preview of the same FIT ID returns `duplicate=false` and offers X again. No duplicate charge was created by this test. [GROUPED](run.mjs#L471) combines the match and amount correction in one save and X correctly stays matched and cleared.

[Each replay step](../../../crates/urbudget-core/src/sync_merge/ordered.rs#L42) runs [financial checks](../../../crates/urbudget-core/src/sync_merge/ordered.rs#L368). [Ownership resolution](../../../crates/urbudget-core/src/sync_merge/ledger_review.rs#L149) can [revoke X](../../../crates/urbudget-core/src/sync_merge/ledger_review.rs#L225) on the temporary claim. The later correction removes Y's claim without restoring X's eligibility.

**Required behavior.** Retain the competing evidence until the final eligibility of each affected leg is known. Resolve a row against those candidates and project the bank index and inferred clears together. The grouped and separate saves must produce the same result when neither intermediate state was published.

### 5. P1 · Repeating a move can undo an explicit clear in the new account

[SAMEA and SAMEB](run.mjs#L331) move the same purchase from Checking to House independently. A explicitly clears it in House. B adds a memo. If A publishes first, the final transaction is in House with B's memo and status **uncleared**. If B publishes first it stays cleared. B never issued an instruction to unclear the purchase. The controls that move away and then back correctly reject an obsolete clear in both orders.

[Clearing logic](../../../crates/urbudget-core/src/sync_merge/edits.rs#L128) starts with the original account legs. [Move normalization](../../../crates/urbudget-core/src/sync_merge/edits.rs#L577) copies the selected account's status along with the account. A default from an equivalent move can overwrite a decision on the destination.

**Required behavior.** Resolve equivalent moves to a single account-leg generation, then apply explicit status decisions for that generation. Entering a new generation can reset an old status once. An equivalent second move must preserve a valid destination clear. Retain the move-away-and-back controls.

### 6. P2 · Undoing two offline edits can erase another device's memo

[UNDO1 and UNDO2](run.mjs#L193) change a memo and optionally a payee on A. A undoes every change before any upload, then adds an unrelated purchase. B publishes its own memo first. Both purchases sync, but B's memo becomes blank after two Undos. The first Undo alone works on protocol 2. On protocol 1 even one Undo can overwrite B.

Immediately after two Undos the visible transaction on A is back to its initial state. Protocol 2 still has journal revisions `[2,5]`. [Cancellation](../../../crates/urbudget-core/src/ordered_edits.rs#L286) looks up the previous budget revision, which can differ from the most recent remaining edit after a cancellation. The SQL also requires a protocol 2 binding. Replaying the remaining inverse sends a write to the memo the user already undid.

**Required behavior.** Cancel against the actual latest unpublished edit and keep revision, dirty state and history consistent. Respect any frozen upload and unknown receipt outcome. Test multiple Undos, Redo and an Undo after an acknowledged write separately. A previously accepted edit may require a compensating edit.

## Why ordering alone did not settle these cases

[Saving](../../../crates/urbudget-core/src/store.rs#L766) captures a batch with field changes and prior values in the same SQLite transaction as the budget. The server orders encrypted publications. A receiving device starts from the accepted checkpoint and replays its own outstanding edits. This avoids applying an accepted change twice.

The gap is in [local replay](../../../crates/urbudget-core/src/sync_merge/ordered.rs#L35). For each queued batch the implementation reconstructs before and after states and [compares them with the accepted state](../../../crates/urbudget-core/src/sync_merge/ordered.rs#L252). [Posting logic](../../../crates/urbudget-core/src/sync_merge/ordered.rs#L165) still infers what changed from these three views and can replace an entire group of values. Intermediate decisions such as revoking a bank claim can feed into the next step. A field-level upload description cannot recover meaning already lost while building the checkpoint.

Keep server ordering, receipts, conditional writes and catch-up. In the shared engine, give each financial action explicit scope, preserve identities and defer destructive projections until dependencies have been resolved. When two writes really do target the same value, the last server-accepted write should win automatically. Keep independently created transactions. None of these findings require a user review queue.

### Replay cost

[Local release workload](replay.rs) with an accepted rename and independent memo edits on distinct purchases. Median of three calls to `Store::apply_ordered_edits` on this Mac. Each iteration verified the resulting transactions and name. Timings include reading the queue and applying it. They exclude the original saves, transport, encryption and UI.

| Transactions | 1 pending save | 10 pending saves | 50 pending saves |
| ---: | ---: | ---: | ---: |
| 1,000 | 1.05 ms | 8.20 ms | 39.28 ms |
| 10,000 | 9.89 ms | 86.52 ms | 412.69 ms |

The implementation clones context and revisits full collections on each replay. This is a measurement of one synthetic workload. It does not establish a phone latency or battery regression. Measure sustained catch-up on phones and avoid repeated full-budget passes for independent edits.

## Verification record

The [desktop](../../../desktop/src/cloud.ts#L200), [Apple](../../../ios/UrBudget/Core/SyncCoordinator.swift#L253) and [Android](../../../android/app/src/main/java/app/urbudget/nativeapp/NativeServices.kt#L155) apps call the native sync service. [Protocol 2](../../../crates/urbudget-services/src/cloud/v2.rs#L2591) and [protocol 1](../../../crates/urbudget-services/src/cloud/sync.rs#L442) use the same Rust reducer. The [Worker](../../../web/src/sync-v2/repository.ts#L111) handles conditional publication and compatibility checks.

| Scope | Result |
| --- | --- |
| Original ordered regression suite | 14/14 with live enabled, 14/14 with live off, 13/13 on protocol 1 |
| **[New 23-case results](observations.txt)** | **8 passed, 15 failed** with live enabled. **8 passed, 15 failed** with live off. **7 passed, 16 failed** on protocol 1. All cases ran. The same 15 scenarios failed in all configurations, plus UNDO1 on protocol 1. |
| Existing broader sync suite | 20 distinct named checks passed across two runs. The first ran 15 and skipped five requiring an old client. The second used the previously built desktop v1.0.20 QA binary for those five and X02. Individual scripts still identify subcases outside their coverage, including an old open connection during migration. |
| Live and HTTP delivery | 29 passes, including setup checks, actual socket catch-up, missed notifications, held commits, dropped responses, retries, batch timing and HTTP repair |
| Local Worker compatibility | Migration, old prepared and fresh writer rejection, restore, interrupted upload retry and atomic reset passed |
| Rust workspace | 2,084 passed, 5 ignored |
| Web | 466 tests passed and project checks passed |
| macOS desktop | 6 Tauri and 171 UI tests passed |
| Apple | 62 tests on each of the iPhone and iPad simulators passed |
| Android | 884 unit tests passed. The native sync runtime test passed on a disposable API 37 ARM64 emulator. |

The new cases use independent native service processes with separate stores, a local Worker and synthetic budgets. They control publication order with `sync_now`, restart the second publisher, unlock the test store, run three sync rounds and inspect the observer and pending flags. When the queues drain they also require all three budgets to match and check the expected financial result. This isolates replay behavior from socket timing. Actual automatic delivery was exercised separately.

These permutations were run through the common native service on macOS. The platform suites check their own hosts. Windows, Linux, physical phones, production infrastructure and every past client version were outside this run. No production data, rollout flags or application code were changed.

## Reproduce from the repository root

Use the repository's Rust toolchain, installed web dependencies and a Node version with `node:sqlite`. The runner loads the existing [test harness](../../../web/scripts/sync-v2-checks.mjs) in memory and substitutes the cases at its entry point. It uses a loopback Worker. Run the commands separately. Each new suite currently exits 1 for the failed expectations.

```sh
cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa
node web/scripts/sync-v2-checks.mjs --ordered
node web/scripts/sync-v2-checks.mjs --ordered --live-off
node web/scripts/sync-v2-checks.mjs --ordered --v1

review=docs/plans/2026-12-21-ordered-edits-review
node "$review/run.mjs"
node "$review/run.mjs" --live-off
node "$review/run.mjs" --v1
node "$review/run.mjs" --only ENDA,ENDB,REPAIR
```

To repeat the release measurement with a temporary manifest and the workspace build cache, run the following in a fresh shell from the same directory.

```sh
r=$(mktemp -d)
mkdir -p "$r/review2-speed"
cat > "$r/review2-speed/Cargo.toml" <<EOF
[workspace]
[package]
name="ordered-review"
version="0.0.1"
edition="2021"
[[bin]]
name="ordered-review"
path="$PWD/docs/plans/2026-12-21-ordered-edits-review/replay.rs"
[dependencies]
urbudget-core={path="$PWD/crates/urbudget-core",features=["test-support"]}
tempfile="3"
[profile.release]
lto="thin"
strip="debuginfo"
EOF
cp crates/Cargo.lock "$r/review2-speed/Cargo.lock"
cargo run --release --offline --manifest-path "$r/review2-speed/Cargo.toml" --target-dir "$PWD/crates/target"
```

## Release criteria

1. Move these reproducers into the permanent suite. Require the correct balances, line IDs, bank ownership, clear status and memo in addition to equal replicas and empty queues. Assert the next unrelated purchase is delivered even after an endpoint collision.
2. Require equivalent outcomes for the same unpublished decisions across save boundaries, restarts, receipt loss and retry. Vary publication order. Preserve automatic last-accepted resolution for genuinely competing writes.
3. Re-run all three configurations and the earlier suites. Exercise an upgraded budget on physical phones and supported desktop operating systems against staging, including older-client rejection, offline catch-up and reconnect. Check replay time on large budgets. Keep production rollout on hold until correctness and compatibility checks pass.
