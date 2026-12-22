# Replace three-way budget merging with ordered edits

21 December 2026 · Architecture proposal and executable proof · [Review cases](2026-12-21-automatic-sync-redesign-review.md) · [Run the proof](#evidence-and-limits)

**Implementation update** — The [shipping code and migration notes](../../web/SYNC_V2.md#what-each-encrypted-update-contains) and [production storage tests](../../crates/urbudget-core/tests/ordered_storage.rs) now accompany this proposal. The isolated proof below remains a reference model. The shared engine captures changed fields at the revision-checked write boundary, including existing whole-form callers. The Worker distributes encrypted checkpoints and orders conditional writes. Rollout remains separate.

**Make the edit the unit of persistence. Remove the general-purpose budget merger from the new format.** Every client saves the decision the person made, applies it locally and uses exactly that decision again if another device publishes first. A single shared Rust function owns the financial outcome. A server receipt determines which changes are final.

For example, moving the $4 transfer in a split to House records only the destination of that line. Correcting a separate $6 food expense to $26 records only that line's new amount. The register derives the $30 total. Neither edit contains enough information to overwrite the other. This is a property of the input types, independent of which device publishes last.

**Recommendation** — build a replacement behind a new format boundary. Keep real-time rollout on hold. This proposal supersedes the [previous plan's](2026-12-20-automatic-sync-architecture.md#smallest-design-that-satisfies-the-requirements) reliance on comparing saved budgets to reconstruct pending work. The executable model is isolated in a Rust integration test. It has no path to user data.

## The whole system

```text
   Editor, shortcut, widget, import, undo, automation
               │ explicit decision with stable IDs
               ▼
       Durable ordered edits in SQLite ─────┐
                                             ▼
   Last accepted encrypted checkpoint ──► apply edits in Rust ──► budget view
                ▲                            │                    and totals
                │                            ▼
                │                    freeze a queue prefix
                │                    and seal its result
                │                            │
                └──── accepted receipt ◄─────┤ conditional server commit
                                             │
                    newer parent ◄───────────┘ rejected attempt
                    fetch it, keep the original edits, repeat
```

At every restart the visible budget must equal `project(apply(accepted, pending))`. A projection can be deleted and rebuilt. A projection cannot generate a new pending edit. An upload attempt cannot modify the pending edits it represents. These constraints remove the feedback loop that turned a provisional bank unmatch into a permanent deletion.

### Where the authority lives

| Durable item | Authority | Lifetime |
| --- | --- | --- |
| Accepted checkpoint | Complete normalized facts at one verified server version and budget incarnation | Replace only on a verified download or matching accepted receipt |
| Authored batches | Local decisions in device order, captured with the edit in one SQLite transaction | Until the corresponding prefix settles, or explicit undo cancels an unfrozen tail |
| Frozen request | Exact sealed bytes, expected version, operation identity, receipt key and end of the captured prefix | Until the matching terminal receipt is durably processed |
| Recovery records | Displaced values, their identities and reasons, plus verified backups at destructive boundaries | Separate from the sync queue and ordinary receive traffic |
| Register, totals, bank lookup indexes and dirty indicators | Derived from the records above | Rebuildable cache only |

An **edit batch** is one atomic user or automation decision. A network request can carry several batches in order. Batching must never change their meaning. The server already serializes successful writes to one budget through [conditional commits and receipts](../../web/SYNC_V2.md). Keep this mechanism, account authentication, encryption, HTTP catch-up and live hints. A server that sees only opaque payloads can still order them.

Each encrypted publication carries a versioned fact checkpoint and the ordered typed changes covered by that attempt, subject to payload limits. Values include explicit removals, stable identities and preconditions. A fresh device can start from the checkpoint alone. Validate any incremental application against the authenticated result. A missing or oversized change section may fall back to loading the complete accepted checkpoint. Outstanding local decisions always come from the device's own queue. Full checkpoint transfer still has a bandwidth cost. Measure that separately before introducing incremental transport.

This design needs neither indefinite server event retention nor a distributed clock. A permanent event log would add compaction, long-lived replay compatibility and another disaster recovery path. Here a client can discard settled work and still reopen a budget from one version.

## One write boundary for every platform

1. The host submits the fields the user touched against the revision displayed in the editor. For a clear action the entire decision is the leg identity, its generation and the explicit value. A form's stale amount, payee and inferred status never enter that write. Reject unknown writable fields at the boundary. Preserve unrelated unknown data losslessly.
2. Rust resolves the action once into typed edits. It fixes generated IDs, effective dates, signed cents, selected matches, allowances and related rows at that point. Reapplying an edit never reruns an importer, an assistant, a schedule generator or a balance calculation that creates a new adjustment.
3. The [SQLite write boundary](../../crates/urbudget-core/src/store.rs#L728) checks the expected revision, account scope, editor guards and file version. It records the batch, inverse or cancellation information and any materialized view update atomically. An explicit un-clear can be a real edit even when the displayed status is already uncleared.
4. One deterministic Rust function applies each batch in order. It establishes postings and money, validates dependent relationships, then projects register values and totals. It returns structured outcomes for displaced or inapplicable decisions. Missing mandatory data, unsupported formats and storage failures preserve pending work and trigger automatic recovery.
5. The delivery service sends only a frozen prefix. Incoming accepted versions can change the inputs to the calculation. They cannot append to the local queue. Native apps share this same path for online and offline saves.

The command registry should require an executable example for each mutation. The test must produce an edit, reopen SQLite, replay it on a newer checkpoint, undo it and check untouched fields. Make unregistered variants fail exhaustive Rust matches. A list of method names cannot establish coverage.

### Rules that carry financial meaning

| Decision | Identity and behavior |
| --- | --- |
| Purchase or adjustment | Allocate the ID once. Two independently confirmed transactions count twice, even if every displayed value is identical. A repeated delivery of the same creation counts once. |
| Split | Every line has an immutable ID before the first editable view. Reordering moves that ID. Insertion creates a new one. Duplication creates fresh IDs and drops unrelated bank ownership. Position never identifies a line across versions. |
| Amount and allocation | Apply the amount to the identified line. For split purchases derive the total from signed lines. For an explicit total with dependent redistribution, capture a single balanced allocation instruction with its required membership and total. Competing incompatible allocations choose one valid set of amounts. Preserve independent destinations, categories, memos and order on surviving lines. |
| Transfer | Source and each destination have separate identities. Validate the combined endpoints, signs and account restrictions. If independent moves create a self-transfer, settle only the conflicting endpoint pair using the last valid accepted move and retain the displaced pair. |
| Clear or reconcile | Bind manual decisions and proofs to a specific account leg and generation. Moving to another account starts a new generation, even when moving back. A repeated identical move must preserve the existing generation or explicitly remap equivalent IDs. A valid reconciliation covers its verified account, amount and date. Otherwise explicit user status takes precedence over inferred clearing. |
| Bank ownership | Map each canonical, account-scoped bank identity to at most one eligible leg. A leg can have multiple claims. Make all aliases refer to the same claim. Validate the challenger against the resulting leg before displacing a valid incumbent. Derive import lookup fields from this map. Never delete a manual purchase to satisfy uniqueness. |
| Assignments, targets and plans | Key assignments by category and month. Key target and income changes by owner and effective month. A linked funding move, card payment, reimbursement, loan or holding adjustment is one atomic financial operation. Keep all unrelated edits independent. |
| Other records | Use stable entity IDs and explicit property sets, removals and anchored reorder operations. Preserve absent versus null. A direct later edit of a deleted record can restore it from its recorded context under the existing policy. A stale annotation on a deleted sibling cannot recreate an allocation. |
| Same decision, different valid values | The last change accepted by the server wins. Local preview is provisional. Save a recoverable copy of the displaced value. Device clocks never choose the winner. |

Every operation needs an explicit rule for a missing target, a changed dependency and an invalid combination. An obsolete optional relationship can expire with a recovery record. A malformed checkpoint cannot be treated as an obsolete financial choice. No ordinary collision requires a sync review screen.

## Retry, undo and recovery

| Event | Atomic change | What stays intact |
| --- | --- | --- |
| Save while offline or during an upload | Append a new local sequence with an immutable batch ID. Update the view. | The accepted version and any frozen request |
| Prepare | Capture a contiguous prefix, parent, scope, exact request and projected result. Freeze them under the revision guard. | All original batches |
| Network loss or restart | Reopen the unresolved request and look up or replay its exact receipt before a new attempt. | Same bytes, attempt ID and prefix |
| Rejected stale parent | Clear only the rejected request. Read the latest checkpoint and apply the same outstanding edits in order. Use a fresh attempt ID for the changed bytes. | The authored batches, including later edits |
| Accepted | Verify the exact identity, digest and receipt. Install the accepted candidate, record displaced work and retire only the captured prefix in one transaction. Rebuild the view from the remaining suffix. | Every later save |
| Already satisfied or ineligible | Settle a prefix locally only when it has no remaining effect against the verified head. Record the outcome and any displaced evidence in the same transaction. | Unrelated valid work |
| Undo | Cancel a safe unfrozen tail. Otherwise append a bounded compensating edit with the original target and generation. | An in-flight request remains immutable |
| Duplicate hint, stale read or old receipt | Ignore it after scope, sequence and version validation. | The latest accepted version and outstanding work |

Keep attempt identity separate from logical edit identity. Scope both to the existing account, key generation, catalog epoch, budget and incarnation. Never replay one budget's queue into a restored incarnation. For a restored installation whose delivery sequence may have been reused, reconcile receipt and causal identity before replay. A fresh installation ID alone cannot prove a create was never accepted. Deduplicate creations by durable entity or occurrence identity. Retain existing restore, account switching, deletion and draft guards.

**The $10 bank race illustrates the difference.** A assigns a debit to X. Offline B assigns it to Y. C corrects Y to $99 before B's commit. B's only pending decision is “assign this debit to Y.” On retry Y is ineligible, so X keeps the match. B never authored “remove X's match.” That removal existed only in a discarded calculation. The direct and interrupted paths must produce the same financial facts.

**Backups have one owner.** Use the SQLite transaction for ordinary clean downloads. Write small recovery entries for genuine displaced values, scoped by identity and accepted operation. Full copies are appropriate for a destructive replacement, first format adoption, deliberate restore or user backup. Deduplicate a verified copy by file identity, revision and operation boundary. Reopen and check the copy before proceeding. A crash after copying can reuse it. A verification failure leaves the original untouched. Keep recovery retention separate from user-requested backups. Avoid enumerating or copying every old database on every wake.

## Cutover without two engines writing the same budget

The storage format selects the only writer permitted for a budget. Reserve a new file, checkpoint and minimum writer version. One budget can cross the boundary once. A rollout flag may stop **new** conversions. It cannot send converted files back through the old writer.

1. **Establish the contract.** Keep the [production-path red tests](2026-12-21-sync-review/run.mjs) unchanged. Add executable fixtures across all command families, editor paths, links, automations, raw patch, undo and restore. Extend the reference model to the unresolved cases below. Agree on the precise result of every ambiguous historical case before conversion.
2. **Build the new core and adapters in isolation.** Separate canonical facts from read models. Keep one way to create, validate, apply and invert a batch. Migrate callers of [command dispatch](../../crates/urbudget-core/src/commands.rs#L123), whole saves, status shortcuts, widgets, Android SMS, Apple shortcuts and desktop edits. A form may carry a display snapshot for validation, never as its proposed replacement. Run both calculations in tests, with no second production writer.
3. **Replace the durable write and delivery contracts.** Extend [the binding and frozen request](../../crates/urbudget-core/src/sync_storage.rs#L588) with an ordered authored queue and captured prefix. Replace [saving a merged candidate as local work](../../crates/urbudget-services/src/cloud/v2.rs#L2587) with installing an accepted head and recomputing the view. Keep the existing publication slot and terminal receipts. Move ordinary receipt handling and recovery into the same store transition.
4. **Ship compatible readers first.** Validate actual supported releases. Fence incompatible writers at the server before the first upgraded publication, including stale prepared writes, restore and deletion. Use protocol 2 for converted cloud budgets. Accounts still using protocol 1 retain their old files and existing account upgrade controls until the standard move is complete. An upgraded budget must never negotiate down to a legacy merge. Keep existing authorization and key-unlock requirements separate from automatic edit resolution.
5. **Convert a budget atomically.** Resolve any unknown upload outcome first. Save and verify the original. Create one accepted bootstrap with complete, stable line and leg identities. Devices racing to bootstrap must adopt the winner's ID mapping. Convert pending legacy work against its exact verified ancestor before binding the new queue. Write the converted facts, pending decisions, migration receipt and format floor together. Verify balances, cleared totals, import ownership, targets, identities and unknown metadata before switching the file.
6. **Retire the old path.** Remove writable compatibility fields, ordinary whole-budget saves, legacy positional matching, grouped transaction selection, duplicate ownership scans and sync-choice prompts from the new runtime. Historical import belongs at the conversion boundary only. After all supported budgets can move, retire the legacy writer. Check that no ordinary code path can call it, including shortcuts or error recovery.

**Hard historical limit.** A previously saved file may have erased the reason for a clear or the correspondence between identical old lines. No algorithm can recover a distinction that both snapshots lack. Preserve the displayed legacy status as explicitly marked historical evidence of unknown origin. Use the original checkpoint and any proven line mapping for pending edits. If identity is genuinely ambiguous, preserve the affected versions, apply a deterministic policy to the smallest inseparable set and continue independent work. Never guess a bank owner or erase a manually entered purchase. The proof detects ambiguity. A complete automatic conversion policy for those cases is still a release requirement.

**Future sharing.** Keep budget identity separate from member and device identity. Authorize the member and device at publication, including a membership change during an upload. Scope delivery, key access, snapshots and recovery to the budget. A revoked device cannot publish from an old pending queue. Member identity supports audit and access control. Acceptance order and stable entity identities still determine financial results. Permissions and key distribution require a separate implementation.

## Evidence and limits

Run from the repository root with the project's existing dependencies. The test target creates temporary SQLite files. It does not use a network connection.

```sh
cargo test --locked --manifest-path crates/Cargo.toml -p urbudget-core --test ordered_edits
```

The [14 executable tests](../../crates/urbudget-core/tests/ordered_edits.rs) passed. The full Rust workspace passed 2,075 tests with five opt-in timing benchmarks ignored. Separately, the [existing native review runner](2026-12-21-automatic-sync-redesign-review.md#repeat-the-review) against a local Worker again had six passes and eight failures. The suites have different scopes and inputs. A green model is evidence for the proposed semantics. The eight production-path failures remain open.

| Check | Observed in the test model |
| --- | --- |
| [Split transfer](../../crates/urbudget-core/tests/ordered_edits.rs#L86) | Both orders end with $4,970 checking, $5,000 Savings and $5,004 House. |
| [Unkeyed lines](../../crates/urbudget-core/tests/ordered_edits.rs#L115) | One shared bootstrap preserves both the $30 total and Coffee through a sibling insertion. Covers identical lines after ID allocation. |
| [Competing earlier bank ID](../../crates/urbudget-core/tests/ordered_edits.rs#L159) | Both orders leave two identities, the right owners, both original purchases and the next independent purchase. |
| [Correction during upload](../../crates/urbudget-core/tests/ordered_edits.rs#L185) | Lost rejection and interrupted acknowledgement yield the same facts as reading the corrected version first. Only X owns the debit. |
| [Account move](../../crates/urbudget-core/tests/ordered_edits.rs#L236) | All three histories reset consistently. A stale clear cannot follow a move away and back. The independent memo survives. |
| [Storage](../../crates/urbudget-core/tests/ordered_edits.rs#L283) | One verified, readable pre-adoption database remains after interruption, retry and 64 clean incoming edits. |
| [Receipt and cancellation](../../crates/urbudget-core/tests/ordered_edits.rs#L315) | A dropped acceptance, competing publication and interrupted local commit preserve the new edit. Two independent same-amount purchases count twice. Unsent undo cannot overwrite a remote edit. |
| [Ordering](../../crates/urbudget-core/tests/ordered_edits.rs#L384) | Six publisher orders × eight early-prepare combinations × two response schedules. All 96 produce the expected memo, recoverable displaced memo, amount, category and manual status. |
| [Older pending edits](../../crates/urbudget-core/tests/ordered_edits.rs#L445) | A uniquely attributable offline category correction converts once and survives an insertion. Ambiguous twins and the wrong ancestor produce no guessed edit. |
| [Other writers](../../crates/urbudget-core/tests/ordered_edits.rs#L542) | Independent effective target months survive, removing a month restores the previous target and a memo-only submission preserves a concurrent amount and clear. |

I also injected seven faults into temporary copies. Each triggered the expected test failure. The faults dropped an amount, retained only one bank claim per posting, removed an owner before checking eligibility, carried a clear onto another account, acknowledged a later edit, copied a database on each download or reused a rejected candidate.

**Scope.** The [model](../../crates/urbudget-core/tests/ordered_edits/facts.rs) projects a limited set of decisions into the real Rust budget validator, balance calculator and monthly target reader. The [replica tests](../../crates/urbudget-core/tests/ordered_edits/replica.rs) use independent on-disk SQLite files and reopen connections at operation boundaries. They simulate one budget, a server ordering conditional commits and replaying receipts, and interruption by transaction rollback. They do not run an actual process kill, the real network, encrypted checkpoint codec, mobile shells or production schema migration. They assume valid input for supported variants, canonical bank IDs, a single date and exact signed amounts. The prototype deliberately uses assertions and full recomputation for tiny fixtures. It is unsuitable as a production library.

**Release gate.** Require the original native runner to pass against the replacement with live on and off, on the same pinned candidate. Exercise real import aliases, tolerance and date rules, simultaneous money redistributions, deletion, reconciliation, links, scheduling, loans, investments, raw edits, mixed-version upgrades, restoration of a cloned installation, power loss, disk full, recovery export, large files and offline queues. Test Windows, Linux, macOS, Android, iPhone and iPad, including physical background suspension. Verify a new device can recover from a checkpoint alone. Measure CPU, memory, upload size, restore reliability and queue drain. Enable live delivery separately from fast saves only after ordinary sync passes.
