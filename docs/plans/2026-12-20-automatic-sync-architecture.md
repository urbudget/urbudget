# Automatic sync architecture and implementation plan

20 December 2026 · [Implementation and verification](2026-12-21-automatic-sync-implementation.md) · [Release audit](2026-12-20-field-sync-release-audit.md) · [Existing delivery protocol](../../web/SYNC_V2.md)

**Keep one shared Rust engine and the existing encrypted budget delivery system. Change what the engine saves and what it allows a competing edit to replace.** Prove the design on clearing and bank ownership first. Keep production live notifications and fast saves off until the correctness gates pass with ordinary sync.

## The decision

The app must answer two questions independently. What did the person do? What is the current financial result? For instance, a manual clear and a bank match can each explain why a transaction appears cleared. Removing the match should remove only its contribution.

Today those histories can produce identical saved budgets. A second problem occurs even when the changed fields are known. The [transaction group](../../crates/urbudget-core/src/sync_merge.rs#L177) can make account, amount, splits and status compete together. A third problem is that the importer, merger and recovery code make overlapping decisions with different information.

| Principle | Implementation decision | Proof required |
| --- | --- | --- |
| Capture changes at commit | Each writer records the independent financial facts it changed in the same SQLite commit as the edit. | A restart before upload preserves the distinction between a manual clear and an inferred clear. |
| Separate independent facts | Keep postings, clearing decisions, bank ownership and reconciliation evidence distinct. | Moving a match changes ownership without deleting a manual purchase. |
| Share financial rules | Rust applies the same eligibility, identity, balance and status rules to a local edit and a merged edit. | The same final posting and evidence give the same result on every host. |
| Resolve the smallest meaningful conflict | Apply edits to identified fields and relationships. Keep only inseparable money changes together. | Both publication orders preserve a valid account move and an independent amount correction. |
| Centralize recovery | Every decision that displaces saved work emits a reason and the affected identity. One service verifies recovery before replacing anything. | A failed backup leaves both versions intact. Retry succeeds without a prompt or duplicate backup. |

**Automatic means** ordinary concurrent edits, duplicate claims, stale uploads, lost responses, restarts and catch-up never ask anyone to choose a version, approve a merge or press Sync. When two writers set the same field to different valid values, the last write the server accepts wins. Independent confirmed postings count separately. Existing protections around signing in, unlocking keys, local unsaved drafts and intentional changes to protected reconciled entries remain separate. An incompatible build preserves its work and resumes automatically once updated.

## Smallest design that satisfies the requirements

```text
User action, import or background job       New server version
                  │                                  │
         Explicit local changes            Decrypt and apply pending
                  │                        changes to accepted facts
                  └───────────────┬──────────────────┘
                                  ▼
                    Shared Rust financial rules
                                  │
                    Recovery check and SQLite commit
                                  │
                    Saved facts vs verified base
                                  │
                Conditional encrypted upload if changed
                                  │
                   Receipt or retry on newer version
```

- **Persist the current facts.** A device that missed ten publications must recover them from the latest encrypted checkpoint. A log on the originating phone cannot solve that case.
- **Reuse current storage and transport.** Keep the [binding, dirty state and prepared request](../../crates/urbudget-core/src/sync_storage.rs#L588), local revision guards, encryption, Worker version checks, receipts, polling and sockets. Keep full checkpoints for new readers, recovery and missed versions. No permanent event history, second upload queue, new cloud database, per-field clocks or host-specific mergers.
- **Use one typed change model.** At edit time, record causes that cannot be inferred later. At publication or rebase, compare those saved facts against the verified shared base to get outstanding changes. Reuse that comparison for the encrypted change description. Net undo before upload cancels the corresponding change. Do not replay UI commands, rerun imports, rerun reconciliation against a new balance or regenerate IDs on receipt.
- **Start with transactions.** Preserve already working rules for plans, assignments and source IDs. Replace the old path for each migrated unit as its tests pass. A temporary comparison run may calculate both results in tests. Only one engine writes.

## The financial model

Use a small typed Rust representation under a versioned transaction metadata field, following the [lossless record helpers](../../crates/urbudget-core/src/stored.rs). Keep existing transaction columns and the host-facing register shape. The proposed names below describe data responsibilities. Omit empty metadata. A transaction with no special evidence should stay cheap.

| Owner | Persisted information | What may change independently |
| --- | --- | --- |
| Posting | Existing transaction ID, origin where known, date, source, destination, payee, memo and other editable properties | Source and destination each have their own value. Validate the resulting account pair. |
| Money allocation | Total and signed amounts by stable split ID, including which lines exist | Keep one balanced allocation on a true collision. Category, subcategory, memo and order follow surviving line IDs independently. |
| Account leg | Transaction ID plus source, destination or split ID, with the owning account | A manual decision is absent, explicitly cleared or explicitly uncleared. A new transaction's default is absent. A moved leg cannot carry the old account's evidence. |
| Bank claim | Existing account-scoped row identity, known aliases, source or same-statement identity where available, target leg, signed amount, allowed currency tolerance and posted date | Ownership is a relationship. A bank-created posting has a distinct origin from a manual posting later matched. Derive a lookup by bank identity from the saved claims. |
| Reconciliation | Leg, account, signed amount and posting date actually verified, with the reconciliation cutoff and the underlying clearing decision | An adjustment is a separate confirmed posting with its own ID. Never regenerate it during sync. |

Store each fact once as an authority. Keep existing `status`, `transferStatus` and bank lookup fields as generated compatibility values while consumers migrate. One Rust function writes them and rejects inconsistent projections. Exclude them from independent merge decisions for upgraded records. Preserve unknown metadata, absent versus null, and existing non-bank fields. Avoid storing statement text, raw messages or whole bank files.

**Status rules.** First decide which explicit status decisions and proofs apply to the surviving leg. A valid reconciliation displays reconciled. Otherwise an applicable explicit user decision wins, then a valid bank match can infer cleared, then the default is uncleared. If an allowed explicit un-clear competes with a valid reconciliation, apply publication order to that status decision and preserve the displaced proof in recovery. An invalid proof cannot displace a valid one. A later intentional local rematch that changes an explicit override must record that change directly. Retain the existing protection against silently unlocking reconciled entries.

**Identity rules.** Use the existing [split identity helpers](../../crates/urbudget-core/src/split_identity.rs#L176). Allocate IDs at commit for new and replaced lines, even when the line count stays constant. Reorder carries IDs, duplication makes new IDs, undo and redo restore IDs, and scheduled occurrences retain shared template identities. Normalize provider IDs consistently. For legacy rows, match a surviving line only when correspondence is unique against the shared version. Never use a position across different versions. When correspondence is unknowable, select one coherent contested allocation, preserve the other in recovery and still apply unrelated edits.

## Implementation sequence

Build in three increments. The first is the smallest end-to-end test of the design. It includes only the pieces of merge and recovery needed to prove clearing and claim ownership. No new-format production writes are enabled during these increments.

| Increment | Scope | Decision before proceeding |
| --- | --- | --- |
| 1. Clearing and one bank row | Steps 1–3 plus the status and claim cases from steps 4–5 on disposable budgets | Run the [timing experiment](#the-first-release-gate). If results depend on seeing an intermediate version, revise the model before adding cases. |
| 2. Posting and recovery | Complete steps 4–5 for transfers, splits, reconciliation and failure recovery on both protocols | Demonstrate correct financial outcomes, readable backups and a drained queue with a third competing writer. |
| 3. All writers and hosts | Step 6, mixed-version migration and release validation | Retire the replaced code and require the full cross-platform matrix before rollout. |

### 1. Freeze the behavior before replacing it

1. Promote the synthetic cases from the release audit into [core tests](../../crates/urbudget-core/tests/sync_changes.rs) and [three-client checks](../../web/scripts/sync-v2-checks.mjs). Include inputs and expected outcomes in the repository so CI is independent of local review artifacts. Keep existing passing tests unchanged.
2. Inventory every writer against [commands](../../crates/urbudget-core/src/commands.rs#L22), [store commits](../../crates/urbudget-core/src/store.rs#L1466) and [history](../../crates/urbudget-services/src/edit_history.rs#L95). Classify each as a user edit, an automatic import, a derived calculation, or adoption of already saved data. Include shortcuts, raw patches, whole saves, scheduled occurrences, assistant changes, widgets and undo.
3. Establish a baseline for ordinary single edits and the 50,000-transaction fixture. Record save latency, merge time, peak memory, encrypted bytes, number of uploads and backups. Keep payload limits and batching behavior in view.

**Step 1 passes when** the tests reproduce the lost manual clear and stale transfer amount separately and detect a wrong register even when all devices agree.

### 2. Introduce the fact representation and safe readers

1. Add a small core module for typed posting facts, leg identity, reading legacy records and producing the existing register view. Keep the domain transaction as the storage boundary. Read old files without rewriting them.
2. Implement lossless load, save, patch, inverse, copy, restore, export and encrypted checkpoint round trips. Expose the same UI results as today for unchanged data. Keep local-only and heavy attachment fields out of sync as today.
3. Implement the version checks and backup path described below before any new writer can be enabled. Reader compatibility and write activation must be independently testable.

**Step 2 passes when** old data loads without changing balances, visible statuses, match history or upload counts. A new reader can recover the new facts from a full checkpoint alone.

### 3. Prove the design on clearing and bank matching

1. Record explicit clear and un-clear in [bulk workflows](../../crates/urbudget-core/src/workflows.rs#L919), the [single-status shortcut](../../crates/urbudget-core/src/store.rs#L1469) and transaction edits. Record the actual effect before creating the patch and inverse. If a form resubmits unchanged displayed status, it supplies no new manual decision. Distinguish an explicit decision even when it leaves the visible value unchanged.
2. Have [bank import](../../crates/urbudget-core/src/bank_import.rs#L1750) record claim evidence and origin. Extract one pure eligibility check from the importer's existing account, amount, sign, tolerance, date and transfer rules. Use it in preview, local apply and merge. Keep preview tokens and ordinary user import choices local.
3. Resolve claims across the complete candidate set after establishing the surviving legs. Index by row and by leg. A valid claim beats an invalid one. For the same bank identity, keep one valid owner by publication order. For competing distinct rows from the same statement on one leg, keep the winner and release the other row for future import. Preserve proven aliases from different sources, independent opposite legs and the importer's ID-less and batch rules. Never infer equivalence from equal date and amount.
4. Revoke only the losing relationship and its inferred effects. Keep separately entered purchases, transfers and intentional adjustments. Deduplicate repeated creation only with unambiguous common source identity. For import-as-new versus attaching to an existing record, distinguish a redundant generated copy from separately confirmed work. Never delete a manual or independently edited posting to satisfy uniqueness.
5. Replace the reconstructed status in [unmatch](../../crates/urbudget-core/src/sync_merge/edits.rs#L577) and the age-dependent ownership fallback in [review_imports](../../crates/urbudget-core/src/sync_merge/ledger_review.rs#L115) for upgraded records. Remove the superseded branches when migration coverage is complete.

**Step 3 passes when** the timing experiment below passes in every variant. A competing bank claim cannot block the next unrelated purchase or cause an independent manual entry to disappear.

### 4. Replace whole-posting selection with one automatic merge

Build a pure Rust function that accepts the last verified common version, the current local budget and the accepted server budget. Return the candidate, the exact displaced decisions and any informational notes. No network, storage, device clock or UI choices inside it.

1. Normalize all three snapshots into the same representation. In [sync_changes](../../crates/urbudget-core/src/sync_changes.rs#L151), describe additions, removals, explicit nulls, values and order by stable identity. The description for a direct successor may accelerate this calculation after checking coverage. A missing, stale or inaccurate description must yield the same result from the checkpoints.
2. Start with the accepted version. Apply only actual local changes from the common version. Keep untouched accepted values. Equal changes are idempotent. If both sides changed the same decision, prefer the pending writer only provisionally. Its version must still win the server's conditional write. Never sort by timestamp or device name.
3. Merge membership and money before line annotations. One-sided allocation changes survive. For incompatible competing amounts, select a whole balanced allocation. Apply compatible endpoint changes independently, including moves of the source or destination. If combining moves would produce an invalid transfer, settle the endpoint pair together. Apply line annotations by surviving ID, then stable order. For a delete racing a direct edit of that same entity, use acceptance order and preserve the displaced version. Never revive a deleted line because a sibling changed.
4. Resolve dependent relationships against the resulting postings. Check both reconciliation proofs against the final leg before choosing a winner. Preserve any valid proof through a classification change. Recompute inferred status, duplicate lookups and financial totals. Preserve both real adjustments when two users independently confirmed them.
5. Validate with [shared financial checks](../../crates/urbudget-core/src/financial.rs#L37). Give each supported collision an automatic result. A broken optional relationship loses its evidence before a posting is sacrificed. If a linked financial edit is inseparable, choose a coherent version of that connected edit only. Unrelated valid work must still publish. Never fall back to replacing the entire budget or silently discarding an unresolved purchase.

Remove upgraded transactions from the [generic group expansion](../../crates/urbudget-core/src/sync_merge.rs#L638), the positional and same-count assumptions in [distribution](../../crates/urbudget-core/src/sync_merge/edits.rs#L352), and independent post-merge rewrites of the same decisions. Leave the generic field merger for plain properties. Keep any necessary legacy decoding at the input boundary.

**Step 4 passes when** the audit's move, split replacement, reorder with insertion, both-reconciled, same-FITID correction, two-credit and changed-date cases pass in both orders. No supported pair of valid edits returns a conflict dialog or an endlessly retried validation error.

### 5. Make saving, retry and recovery one contract

Share the decision and backup code between [protocol 1](../../crates/urbudget-services/src/cloud/sync.rs#L370) and [protocol 2](../../crates/urbudget-services/src/cloud/v2.rs#L2558). Keep protocol-specific transport and receipt mechanics. Implement the following transitions.

| Event | Required transition |
| --- | --- |
| Local commit | Check the expected revision. Write facts, projected rows, schema and dirty state atomically. Build the inverse from the same facts. Undo restores causes as well as displayed values. |
| Newer head arrives | Verify identity, generation, incarnation, ancestry and draft guard. Calculate the result and recovery requirements. Recheck the local revision. Save the verified remote base, resulting budget and outstanding changes together using the existing store contract. |
| Competing work would be displaced | A common decision helper records which side and entity lost information. Verify the local pre-merge backup and any required displaced server copy before changing the base or publishing. Reuse an identical verified copy on retry. Replace the scattered recovery booleans as callers migrate. |
| Ready to publish | Freeze one request for the current revision and expected remote version. Reuse the existing upload slot. Publish only a non-empty net difference. |
| Server rejects a stale parent | Fetch the newer head and repeat with the still-pending financial changes. Imported server values, inferred statuses and computed totals cannot become newly authored edits on retry. |
| Response lost or app killed | Resolve the frozen request before issuing another. Protocol 2 verifies its [receipt](../../crates/urbudget-core/src/sync_storage.rs#L1033). Protocol 1 rechecks the revision and stored base. An acknowledgement covers the captured revision only. Later saves stay dirty. |
| I/O or backup failure | Preserve both inputs, keep local work durable and retry automatically with backoff. Other budgets continue. Never mark an unverified save synced. |

Require a test where a third writer changes the head between merge and upload. Repeating the merge must give the same independent edits as applying the original outstanding changes once to the newest version. If normalizing a relationship would erase information needed on retry, keep the underlying decision in the saved facts until the outcome is known. Do not reconstruct it from the displayed result.

Handle malformed data, unsupported versions, untrusted ancestry and lost authorization separately from financial conflicts. Preserve data, surface a truthful non-interactive status and resume on recovery. Do not repeatedly submit unchanged invalid input, bypass a write fence or claim success. Keep the existing account, deletion, restore and draft protections.

**Step 5 passes when** the actual recovery files contain the displaced values for status, amount, claim, removal and competing allocation changes. Inject interruption before and after backup, local commit, prepare, server commit and acknowledgement. A second pass adds no duplicate postings, uploads or recovery copies.

### 6. Cover every writer and retire competing paths

| Area | Work and required tests |
| --- | --- |
| Register, bulk actions, assistant, shortcuts and widgets | Pass explicit actions or revision-bound changed fields. Preserve engine-owned metadata on partial saves. A stale form cannot submit its untouched fields as new decisions. Include offline edit, undo, redo and restart. |
| Imports and automation | Exercise bank files, connected imports, SMS, scheduled entries, transfers, cards and loan payments. Retain source, occurrence and link identity through retries. Test imports that bypass the normal editor. |
| Planning | Preserve assignment identity by month and category, linked movements as one operation, targets by category and effective month, income by effective month, and SMS history by message ID. Test final-row removal, independent months and overlapping moves. |
| Other records | Keep keyed merges for accounts, categories, payees, schedules, settings and notes. Preserve loan, reimbursement and investment invariants. Recompute derived balances. Use a fixture for every write family, including additions, edits, deletion, duplication and reorder where applicable. |
| Whole-budget paths | Distinguish restore, initial import, adoption, fresh start and upgrade from an ordinary edit. Do not copy bank identity to a duplicated posting, replay automation on download or treat metadata migration as a user edit. |

Add a coverage test beside the [command registry](../../crates/urbudget-core/src/commands.rs) that fails when a new writer lacks a declared owner and a round-trip fixture. Test raw patch and whole-budget entry points separately. Keep preview and commit in agreement, including the optimized status path. Remove replaced heuristics and obsolete automatic review branches in the same change that switches their ownership. There must be one production implementation per decision.

**Step 6 passes when** all write families have coverage. A new ordinary property needs a storage definition and a round-trip test. Only genuinely linked financial changes need a specialized rule.

## Client responsibilities

| Location | Changes |
| --- | --- |
| [Shared services](../../crates/urbudget-services/src/edit_history.rs) | Own the edit contract, merge result, backup policy and automatic retries. Return final changed budget IDs, revisions and pending state. Do not return financial choices to the hosts. |
| [Desktop](../../desktop/src/bridge.ts) and [Tauri](../../desktop/src-tauri/src/edits.rs) | Exercise the light patch path, open editor, second window, background adoption, application exit and restart on macOS, Windows and Linux. Keep typed change generation in Rust. |
| [iPhone and iPad](../../ios/UrBudget/Core/BudgetStore.swift) | Verify the shared service bridge, background task, widget edits, protected storage, foreground catch-up and refresh of the active revision. Test phone and tablet layouts. |
| [Android](../../android/app/src/main/java/app/urbudget/nativeapp/SqliteBudgetStorage.kt) | Verify activity and WorkManager coordination, process death, queued bank texts, widgets, stale editor guards and refresh after background completion. |
| [Worker](../../web/src/sync-v2/repository.ts) | Retain the encrypted immutable payload, conditional commit, receipts and recipient notifications. No plaintext financial fields or merge rules on the server. Keep budget identity independent of author and device for future sharing. Membership, key distribution and revocation are separate work. |

Remove financial choice entry points from [desktop](../../desktop/src/CloudSettings.tsx), [Apple](../../ios/UrBudget/Screens/Sync/AccountSyncView.swift) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/CloudScreen.kt) once pending legacy reports automatically rerun from saved state. Discard stale review tokens, never saved edits. Retain local edit confirmations, security actions and voluntary backup restore. In [legacy download](../../crates/urbudget-services/src/cloud/sync.rs#L1204), finish the library initialization job after the verified download and tracking write. Assert the pending indicator clears without restart. Keep startup repair for interrupted jobs.

## Migration and mixed versions

1. **Separate version numbers.** Proposed next versions are budget schema 4, SQLite storage protocol 5 and encrypted envelope 4. Cloud protocols 1 and 2 stay unchanged. In [format.rs](../../crates/urbudget-core/src/format.rs), explicitly map schema 2 to storage 3, schema 3 to storage 4 and schema 4 to storage 5. Pin existing schema-3 reasons to 3 before raising any maximum. Keep the new reader's maximum independent from the default writer. Check the same distinction in migrations, fixtures, draft imports and opening rules.
2. **Read before writing.** Ship capable readers on all hosts before enabling new writes. Do not rewrite a library at startup. A budget adopts the floor when it first needs the new facts or receives them. Take and verify a backup before upgrading. In one transaction, [adopt the schema](../../crates/urbudget-core/src/store.rs#L369), update the storage protocol, install the new writer fences and save content. Test a connection opened before the upgrade. Never lower the floor on undo, compaction or removal of the last claim.
3. **Treat unknown history honestly.** Retain legacy status, valid bank identities and evidence that can be established. Represent ambiguous historical clearing as a preserved legacy value of unknown origin. Never assert a manual clear, verified statement date or reconciliation that was not recorded. Keep the pre-existing status if an ambiguous historical claim is later displaced. A new explicit decision supersedes that fallback. For older unkeyed splits, adopt shared IDs on the first applicable edit and reconcile simultaneous adoption against the same base. Preserve a coherent allocation on ambiguity.
4. **Protect every publication.** Both protocols must require a capable reader for every checkpoint containing upgraded data, including initial creation, restore, reset, migration, no-parent and size-limit fallback. Update [publication encoding](../../crates/urbudget-services/src/cloud/sync.rs#L166) and [v2 decoding](../../crates/urbudget-services/src/cloud/v2.rs#L572). Leave encrypted size limits intact. An unsupported client stops before merge or write and keeps local data. Resolve any already-prepared request by its original identity and receipt. Never change its payload in place.
5. **Exercise the upgrade.** Test old-first and new-first writes, stale prepared requests, interrupted upgrades, returning devices that skipped versions, local downgrade, restore from an old backup and v1-to-v2 adoption. With no trusted base, preserve both versions and existing identity safeguards. Never infer a deletion from absence. Use actual supported release binaries in addition to the frozen development build. Upgrade and restart must drain compatible pending work without conflict review.

## Acceptance tests

### The first release gate

Use two existing purchases X and Y, both initially uncleared. A matches one statement row to X. B matches that row to Y and publishes last. C is a fresh or restarted reader. Repeat each row with live delivery enabled and disabled.

| Before A matches X | Expected X after convergence | Expected Y |
| --- | --- | --- |
| No manual clear | Uncleared, no claim | Cleared, owns the row |
| A manually clears X and both saves upload together | Cleared, no claim | Cleared, owns the row |
| A uploads its manual clear. C receives it. B misses that version. | Cleared, no claim | Cleared, owns the row |
| All devices receive the manual clear before matching | Cleared, no claim | Cleared, owns the row |

Now reverse the winner. X owns the row and Y loses only the inferred clear. Repeat with a manual decision on Y. Assert that the two histories with and without a manual clear are distinguishable in storage and after decryption, even when the visible register is identical. After restart, add a purchase on the former losing writer. It must reach all peers without intervention.

### Required regression matrix

| Risk | Pass condition |
| --- | --- |
| Stale amount or overwritten split | Moving either transfer endpoint and correcting −100 to −210 yields the new endpoint and −210. A −60 fuel reclassification survives replacement of −40 bills with −150 rent. Check IDs, order, balances and spending in both orders. |
| Bank evidence | Two distinct same-statement credits on one split consume one row. The other remains importable. Correcting a FITID amount retains its valid proof. A move outside the date window releases a new match. Include aliases, tolerance, equal receiving legs, manual purchases and new transfers. |
| Reconciliation and recovery | Both sides reconcile different amounts. Only a proof matching the final posting survives. Explicit opposing status changes leave a readable recovery copy. Separate confirmed adjustments remain separate. |
| Batching and retries | Hold user actions, causal order and the accepted winner constant. Vary batching, missed versions, scheduling, foreground suspension, restart and replay. The final financial results must be identical. Include a save during upload, lost receipt, rate limiting, offline upgrade and a third writer. |
| Planning, lifecycle and compatibility | Keep all original seven fixes, protected edits, SMS deduplication, automatic stale deletion cancellation, different-account isolation, reset and restore behavior. Verify pending flags before restart. |

**Test at three levels.** Use pure Rust fixtures and generated sequences for independent changes, idempotence, retry and valid final balances. Run three real native processes with separate SQLite stores and local D1/R2 through both protocols. Exercise actual host bridges and lifecycle hooks on the [desktop CI matrix](../../.github/workflows/sync-v2.yml), Apple simulators and Android emulator, then physical phones and tablets, including a mixed desktop-to-phone run. Add the new cases to CI and expand path filters to include bridge, edit and status UI changes.

Reproduce all 16 original runs plus the expanded release-audit cases. Vary exact, missing, empty and incorrect change descriptions. Keep the existing 900-edit and 50,000-transaction stress tests. Compare against step 1 for performance. Require correct business outcomes, one active bank owner where applicable, readable recovery, no new prompts, empty queues and no second upload on a no-op pass. Passing old snapshots alone is insufficient because some encode the defect.

## Release and rollback

1. **Development only.** Complete the first milestone, then steps 4–6. Run the full Rust, Worker, desktop, Tauri, Apple and Android suites on one pinned revision. Keep migration, release-binary and device evidence with the run.
2. **Ordinary sync first.** Validate reader rollout, then enable upgraded writes for internal budgets. Verify polling, cold start and mixed-version recovery before expanding. A production writer switch may stop further adoptions but must always honor an already upgraded budget. No manual account migration is required by this redesign.
3. **Live delivery last.** Use the [existing rollout controls](../../web/SYNC_V2.md#enablement-and-rollback) for observation-only notifications, then 1%, 5%, 25% and 100% by recipient. Keep fast saves disabled until live delivery is stable, then test and stage them independently. Compare queue age, retry rates, failed backups, validation failures, convergence time, upload size, connection cost and battery use against ordinary sync. Collect counts and timings only.
4. **Stop immediately** on lost or duplicated postings, wrong balances, an ordinary conflict requiring a person, an unrecoverable displaced decision or a reproducibly stuck budget. Turn off fast saves and live delivery for scheduling faults. For a financial defect, stop new format adoptions and use the existing v2 publication pause if needed. It does not stop protocol 1. Keep readers, local saves where safe, pending requests, backups and receipts intact. Ship a compatible forward correction. Never downgrade upgraded files or rewind the cloud database separately from its objects.

**Definition of done.** One shared implementation makes the financial decisions. A compatible device can start from the latest checkpoint, recover its own offline work and reach the intended register automatically, regardless of notification timing.
