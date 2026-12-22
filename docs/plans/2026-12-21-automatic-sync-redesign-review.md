# Automatic sync redesign release review

**Follow-up** — These findings describe the pre-replacement build. See the [ordered edits implementation](../../web/SYNC_V2.md#what-each-encrypted-update-contains) and [executable regression cases](../../web/scripts/sync-v2-ordered.mjs) for the current behavior. The original reproduction command runs the same cases as CI.

21 December 2026 · [Six-phase design](2026-12-20-automatic-sync-architecture.md) · [Implementation record](2026-12-21-automatic-sync-implementation.md) · [Reproduction runner](2026-12-21-sync-review/run.mjs)

**Hold production live notifications and fast saves.** Four reproducible cases can lose an independent change or block a budget. Two more affect clearing consistency and recovery storage. These failures also occur with live delivery disabled. The transport tests passed. The cases below exercise decisions made on the client after receiving a valid checkpoint.

The release criterion is automatic operation. Independent purchases and intentional adjustments must survive. For two valid edits to the same decision, the last accepted publication wins. An invalid match cannot displace a valid one. No case below requires a user to review a sync conflict.

## What passed and what remains open

| Phase | Evidence | Remaining risk |
| --- | --- | --- |
| 1 · Characterize behavior | All 33 focused core cases passed. The native suite has controls for ownership, both upload orders, restart and account balances. | Existing tests missed cases where three replicas agree on the wrong balance. The new cases check the specific financial outcome and the next write. |
| 2 · Safe readers and storage | Older budgets upgraded with the writer enabled. An already upgraded budget preserved a manual clear with either build policy. | New adoption is disabled by default outside debug builds. The upgrade path writes a duplicate backup. Verify the supported release readers before adoption. |
| 3 · Clearing and bank ownership | A single competing match preserved the manual clear with the new writer. The reverse order of the multiple-match case drained normally. | One publication order blocks a budget. Moving a cleared purchase can depend on its memo history. |
| 4 · Merge independent changes | Stable line IDs preserved an independent category change during insertion in both orders. | A destination change on an identified split and insertion on an older split still reach the whole-transaction fallback. |
| 5 · Retry and recovery | The existing dropped-response, reconnect and receipt tests passed. | A stale conditional commit can turn a provisional removal into a permanent one. Clean receivers accumulate full backups. |
| 6 · Writers and hosts | The desktop, Apple and Android focused checks passed. Shared Rust commands reproduce the findings without UI automation. | [Command coverage](../../crates/urbudget-core/src/commands.rs#L569) compares a hand-written list of names. Forward and inverse checks run only when a successful fixture executes. Adding a name alone can satisfy the inventory test. Require an executable fixture per registered method. The complete Android suite has two failures. |

## Findings

### 1 · P1 · A split transfer can overwrite a correction on another line

**Cases** `TARGETeditor` and `TARGETamount`. Start with $5,000 in checking and a $10 outflow split into $6 of food and $4 transferred to Savings. Both lines have stable IDs in schema 4. One device directs the transfer to House. The other corrects food to $26 and the total to $30.

| Last writer | Checking | Transfer received by | Outcome |
| --- | ---: | --- | --- |
| Destination editor | $4,990 | House | Lost $20 of the expense |
| Amount editor | $4,970 | Savings | Lost the new destination |
| Required in either order | $4,970 | House | Both edits survive |

All clients agreed, including the restarted reader, and their queues were empty. [The keyed merger](../../crates/urbudget-core/src/sync_merge/edits.rs#L385) and [the positional fallback](../../crates/urbudget-core/src/sync_merge/edits.rs#L478) both reject a changed split destination. [Endpoint handling](../../crates/urbudget-core/src/sync_merge/edits.rs#L399) only handles an unsplit transfer. [The transaction group](../../crates/urbudget-core/src/sync_merge.rs#L180) then lets the last writer replace the entire allocation.

**Required change.** Merge the destination on each surviving line by its stable ID. Select money and membership separately. Validate the resulting account pair and signed amounts, and limit a true conflict to the smallest inseparable change.

### 2 · P1 · Inserting a line on an older split loses a separate category or amount

**Cases** `LEGACYeditor` and `LEGACYamount`. The schema 4 budget contains two older lines without IDs. One device changes only the first line from Food to Coffee. The other leaves that $6 line untouched and expands the second $4 line into $23 and $1. The total becomes $30.

Publishing the category last restored $10 and dropped the third line. Publishing the amount last restored Food. The first line was uniquely identifiable. Replaying both orders with IDs in the original budget passed (`CONTROLeditor` and `CONTROLamount`).

[Identity allocation](../../crates/urbudget-core/src/split_identity.rs#L183) can assign IDs when a transaction expands. This leaves the common version and the other branch without those IDs. [The keyed path](../../crates/urbudget-core/src/sync_merge/edits.rs#L311) requires IDs in all three snapshots. [The remaining path](../../crates/urbudget-core/src/sync_merge/edits.rs#L465) refuses unequal lengths.

**Required change.** Resolve uniquely attributable legacy lines against the common version before comparing changes. Preserve their identities through edits. Keep ambiguous allocations coherent without discarding a uniquely identified sibling's annotation. Include a negative test with indistinguishable siblings.

### 3 · P1 · Competing for an earlier bank match can stop later purchases from syncing

**Cases** `ALIASsingle` and `ALIASdouble`. Start with two independent purchases X and Y. Device A explicitly matches two different statement IDs to X in separate imports. The actual preview offers X as previously matched for the second import. Device B matches the first ID to Y offline. This input is supported by [desktop](../../desktop/src/steps.ts#L37), [Apple](../../ios/UrBudget/Screens/Imports/BankReview.swift#L333) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/EditorPreparation.kt#L333).

When A published first, B returned “Two entries claim the same bank transaction.” A new unrelated purchase on B never reached the reader after restart, unlock and three more passes. Protocol 2 still showed pending work. Reversing publication order delivered the next purchase and preserved both IDs on X.

[Import](../../crates/urbudget-core/src/bank_import.rs#L1944) records all row identities but only the latest match per account. [Duplicate detection](../../crates/urbudget-core/src/sync_merge/ledger_review.rs#L6) indexes all rows. [Removal](../../crates/urbudget-core/src/sync_merge/ledger_review.rs#L135) searches that latest match and split markers. The older claim is missing from its search, so the [fallback](../../crates/urbudget-core/src/sync_merge/ledger_review.rs#L165) rejects the existing purchases.

**Required change.** Use one ownership index for detection and removal, built from all claims per account leg and their bank identifiers. In the failing order move only the first claim to Y, retain the second on X and keep both purchases. Test the next unrelated write after a restart.

### 4 · P1 · Retrying an upload can erase the only valid bank match

**Cases** `DIRECT` and `RETRY`. A matches a $10 debit to X. Offline, B matches the same debit to Y. C downloads A's version, then corrects Y to $99. Only X can now match the $10 debit.

| When C publishes | X after B restarts and the clients settle | Y |
| --- | --- | --- |
| Before B reads | $10, cleared and matched | $99, uncleared and unmatched |
| After B prepares its upload, before the conditional commit | $10, uncleared and unmatched | $99, uncleared and unmatched |

The same correction reached the server ahead of B in both cases. All three clients agreed with no pending work. The [existing rebase test](../../web/scripts/sync-v2-checks.mjs#L291) changes an unrelated field. Here the third change invalidates the pending winner.

[Protocol 2](../../crates/urbudget-services/src/cloud/v2.rs#L2547) saves the [provisional result and latest remote parent](../../crates/urbudget-services/src/cloud/v2.rs#L2587) before acceptance. [The store](../../crates/urbudget-core/src/store.rs#L1947) retains the difference as pending. On retry [the claim merger](../../crates/urbudget-core/src/posting_facts.rs#L659) treats the missing X match as an intentional removal. The Y claim is no longer eligible.

**Required change.** Keep the original outstanding decision, or its compact equivalent, until acceptance. After a stale parent, reapply that decision and subsequent local edits to the newest verified head. Test restart on both sides of the failed commit and compare the result with a single merge against the same final head. Preserve receipt handling for an accepted write whose response was lost.

### 5 · P2 · Moving a cleared transaction depends on an unrelated memo

**Case** `MOVE`. Three schema 4 purchases in Checking were manually cleared. X was cleared once. Y was cleared, uncleared and cleared again. Z followed Y's sequence and then received a memo. After convergence, another client moved each purchase to Savings with the displayed status unchanged. X and Z stayed cleared. Y became uncleared. This occurs through the ordinary save command without conflicting edits.

[Manual clearing](../../crates/urbudget-core/src/posting_facts.rs#L327) can leave status as the only stored evidence. [Projection](../../crates/urbudget-core/src/posting_facts.rs#L540) can drop a standalone positive manual fact. [The edit path](../../crates/urbudget-core/src/posting_facts.rs#L735) returns early if no fact record exists, bypassing its account-move reset. The memo changes which representation survives.

**Required change.** Apply the [account-leg rule](2026-12-20-automatic-sync-architecture.md#the-financial-model) on every account move, regardless of evidence representation. A new account starts uncleared unless explicitly acted on. Cover source, destination and split moves through save, bulk edit, undo and restart.

### 6 · P2 · A clean observer accumulates full backups, including a duplicate on upgrade

**Case** `SPACE`. An untouched schema 2 follower started with zero backups. One bank match on another device upgraded it to schema 4. Two SQLite copies both contained revision 1. Eight separately delivered memo edits resulted in ten files containing revisions `9, 8, 7, 6, 5, 4, 3, 2, 1, 1`. The follower configured to retain five had `9, 8, 7, 6, 5`.

[Merge protection](../../crates/urbudget-services/src/cloud/sync.rs#L375) backs up a populated budget even for clean downloads. [Schema adoption](../../crates/urbudget-core/src/store.rs#L1958) passes `false` to the [already-backed-up check](../../crates/urbudget-core/src/store.rs#L1777). Each [backup](../../crates/urbudget-core/src/store.rs#L2023) copies the database. [Default retention](../../crates/urbudget-core/src/store.rs#L1029) keeps all of them. The duplicate is a concrete defect. The rate of growth is a capacity risk. The test did not exhaust storage.

**Required change.** Reuse one verified backup for the same local revision. Separate rolling copies made for ordinary downloads from recovery for displaced work and user-requested backups. Test storage growth, retention and restore on a large budget. Keep the verified pre-upgrade copy and never discard unaccepted work to meet a cap.

## Separate release dependency

The [writer policy](../../crates/urbudget-core/src/posting_facts.rs#L14) uses the file schema, Rust debug assertions and a compile-time opt-in. The [Worker switches](../../web/wrangler.jsonc#L55) control delivery independently. The repository defaults for live notifications and fast saves are off. The deployed environment was not queried.

With debug assertions disabled for the Rust core, the three-client test explicitly cleared X, matched X, restarted the writer and then gave the same claim to Y through a later publication. These are local QA binaries with the production decision branch exercised. They do not certify a signed app.

| Starting schema | Build variable | Result after Y wins |
| --- | --- | --- |
| 3 | Unset | Stayed at schema 3. X lost the manual clear. |
| 3 | `URBUDGET_WRITE_POSTING_FACTS=1` | Upgraded to schema 4. X remained cleared. |
| 4 | Either | X remained cleared. |

This is the intended reader-first rollout policy. New budgets [normally start at schema 3](../../crates/urbudget-core/src/format.rs#L30). Enabling live delivery alone leaves this behavior unchanged. Verify read compatibility on all supported releases before starting any new adoptions.

## Verification record

Reviewed a changing local checkout based on `fd2641fd`, including uncommitted implementation and editor work. These are local development results. They span several builds. No deployment or production data was used.

| Target | Result during this review |
| --- | --- |
| Rust workspace including Android and Apple bridges | 2,061 passed, 5 opt-in benchmarks ignored. Includes the 33 focused merge tests. |
| Worker | Type-check and 466 tests passed. Local D1/R2 protocol verification passed. The instance runner passed 15 live, 10 preflight, 2 batching and 2 live-off checks, including repeated setup. |
| Original three-client controls | `FIELD-MERGE`, `FACTS`, `FACTS-V1` and `FACTS-REBASE` all passed with the normal development build. |
| Desktop on macOS | 171 focused UI tests and 6 Tauri tests passed. |
| Apple | 62 focused tests passed on each of an iPhone simulator and an iPad simulator. |
| Android | Debug app and instrumented test targets built. All 30 focused sync unit tests passed, plus the emulator lifecycle test. The full unit run passed 884 of 886. [InvestmentReportsTest](../../android/app/src/test/java/app/urbudget/nativeapp/InvestmentReportsTest.kt#L306) and [PageLoadingGuardTest](../../android/app/src/test/java/app/urbudget/nativeapp/ui/PageLoadingGuardTest.kt#L111) failed outside the focused suite. Neither is counted as a sync defect. |

The new suite uses three independent native Rust processes with different SQLite stores, test accounts and a local Worker. It invokes sync at controlled points so publication order is reproducible. The existing live instance tests cover automatic socket delivery separately. The shared-engine failures apply to clients using these paths. They were not independently reproduced through each platform UI.

| New checks with the writer enabled and core debug assertions off | Passed | Failed | Scope |
| --- | ---: | ---: | --- |
| Protocol 2, local live and fast saves enabled | 6 | 8 | All 14 cases |
| Protocol 2, both switches disabled | 6 | 8 | Identical failures |
| Protocol 1 | 6 | 7 | 13 applicable cases. The conditional commit hook is specific to protocol 2. |

The eight failures are two orders per split case plus `ALIASsingle`, `RETRY`, `MOVE` and `SPACE`. Protocol 1 starts at schema 2 or 4 because [the sender deliberately refuses schema 3](../../crates/urbudget-services/src/cloud/sync.rs#L600). A preliminary schema 3 setup rejection was excluded. The protocol 1 runs use the current client in legacy mode. Compatibility with older released binaries still needs testing.

## Repeat the review

From the repository root use the project's installed Rust and web dependencies and Node with `node:sqlite`. The [runner](2026-12-21-sync-review/run.mjs) reuses the [local harness](../../web/scripts/sync-v2-checks.mjs) in memory and leaves the checked-in suite unchanged. It returns a nonzero status for failed assertions. Run each command independently. `OBS` lines show measured results. All money values in the runner are in cents.

```sh
# Check the reader-only rollout policy. WRITER3 demonstrates the old behavior.
unset URBUDGET_WRITE_POSTING_FACTS
cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa \
  --config 'profile.dev.package.urbudget-core.debug-assertions=false'
node docs/plans/2026-12-21-sync-review/run.mjs --only WRITER3,WRITER4

# Select the new writer for this QA build only.
URBUDGET_WRITE_POSTING_FACTS=1 cargo build --locked --manifest-path crates/Cargo.toml \
  -p urbudget-services --example sync_qa \
  --config 'profile.dev.package.urbudget-core.debug-assertions=false'
node docs/plans/2026-12-21-sync-review/run.mjs
node docs/plans/2026-12-21-sync-review/run.mjs --live-off
node docs/plans/2026-12-21-sync-review/run.mjs --v1

# Restore the standard development QA build and compare the baseline.
cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa
cargo test --locked --manifest-path crates/Cargo.toml --workspace --no-fail-fast -- --test-threads=4
(cd web && node scripts/sync-v2-checks.mjs --only FIELD-MERGE,FACTS,FACTS-V1,FACTS-REBASE)
```

## Production decision

1. Fix the shared transaction merge, ownership lookup and retry semantics first. Require both upload orders, the two timing variants, restart, exact balances and a subsequent unrelated write in CI. Keep resolution automatic.
2. Apply one clearing rule on account moves and one verified backup decision per revision. Measure restore reliability and growth on a large receiving budget. Make the writer inventory exercise actual fixtures. Resolve the two remaining Android failures before sign-off.
3. Pin a candidate and verify ordinary sync, adoption, downgrade protection and recovery with supported release binaries. Windows, Linux, signed builds, physical phones and tablets, mixed-device background suspension and memory under large budgets remain unverified in this round.
4. Roll out compatible readers before new writers. Once the financial gates pass, stage live notifications separately from fast saves. Monitor delivery delay, repeated merge errors, pending work, backup growth and balance invariants on synthetic canaries. Preserve the newer readers and pending work on rollback.
