# Finishing the Rust budget engine and automatic sync

**Original design · [Implementation and test results](results.md)**

[Release tests](acceptance.md) · [Last reproduction report](../2026-12-21-sync-architecture-audit/recheck/README.md) · [Current protocol](../../../web/SYNC_V2.md)

## Decision

Keep the database ordering, encrypted delivery, durable queue, receipts, WebSocket wakeups and Rust accounting modules. Change the boundary between **what the person asked to do** and **what the engine actually wrote**. Only pending work needs to be reconsidered when another device publishes first. Once a save is accepted, its effects are facts.

The engine should be complete enough that adding a new kind of budget action normally changes a Rust domain module, its input controls and its tests. It should require no changes to the Worker, retry code, WebSocket handler, Undo algorithm, trace collector or individual platform accounting logic. A new persisted data type can still require a schema change.

**Keep production activation on hold.** The disconnected Undo regression reproduced again in the standalone Rust and SQLite test during this design review. After restart, the two cells held $100 and $0 instead of $80 and $20. A competing memo left the move intact. Changing the notification interval cannot fix this. The service reply adapters have changed since the previous review and need fresh native tests.

### Why the earlier work kept finding new problems

| Current path | Information that gets lost | Consequence |
| --- | --- | --- |
| [Command execution](../../../crates/urbudget-core/src/commands.rs) mutates a budget, captures a patch and usually skips an empty patch. [The writer](../../../crates/urbudget-core/src/ordered_edits/actions/writer.rs) reconstructs parts of the action. | Explicitly setting a value can look identical to omitting it. | A zero assignment wins or disappears according to how SQLite stored the previous zero. |
| [The executor](../../../crates/urbudget-core/src/ordered_edits/actions.rs) combines separately captured fields and dependencies. | A change of route can require a specific posting form. A card depends on a payment category even if the purchase never names it. | Two locally valid commands can produce an invalid transfer or an incomplete account and block later saves. |
| [History](../../../crates/urbudget-services/src/edit_history.rs) holds an inverse patch. [The history planner](../../../crates/urbudget-core/src/ordered_edits/actions/history.rs) tries to recover its groups. [Movement history](../../../crates/urbudget-core/src/workflows.rs) starts from local amounts. | The predecessor at the position that finally committed may be different. | A valid owner check allows the wrong Undo. An assignment can be correct while its history is wrong. |
| [Ownership](../../../crates/urbudget-core/src/ordered_edits/actions/owners.rs) predicts targets before execution. | A replacement discovers additional affected rows as it runs. | The trace omits the writer whose funds the replacement consumed. |
| [Runtime](../../../crates/urbudget-services/src/runtime.rs) and hosts decode replies separately. | A successful database write may be indistinguishable from a failed invocation to a caller. | The native app can report failure or retry a saved action. Test the actual host boundary. |

Most of these failures share a cause. Several components construct a different account of the same edit. Their answers agree in the usual single-device case. The first time the parent changes, each component can still be internally consistent while the budget is wrong.

### Three checks that settle the architecture

1. **Can we replay a committed save without the original feature code?** A received edit must be understandable using stable write primitives and schema checks alone. Later changes to allocation rules cannot change a historical result.
2. **Can we discard every provisional calculation?** Starting with the verified base, pending requests and pinned evidence for referenced history must reproduce the visible budget and all pending outcomes. An old preview, UI patch or diagnostic trace must never be required.
3. **Can we prove the result is right even if every replica agrees?** An independent example or model must specify expected money, references and history before the test runs. Three identical copies of the wrong budget fail.

## One edit from input to display

```text
Form / widget / assistant / import / scheduled job
                 │ explicit decisions, local request ID
                 ▼
Rust author ──► immutable save containing ordered atomic groups
                 │ stored locally while pending
                 ▼
Rust executes against one exact parent through a recording write interface
                 │
                 ├──► local rows, UI changes and provisional history
                 ├──► private reversal data for this execution
                 └──► encrypted forward effects, conditional on that parent
                                      │
                       database accepts once or rejects stale parent
                                      │
                 receipt ─────────────┴──► peers fetch and apply in order
                                      │
                       Rust derives balances, targets and reports
```

A **save** is the visible action with one stable ID, one SQLite commit, one Undo step and, when published, one edit receipt. A **group** is the smallest decision that must succeed or fail together. A memo and a flag can be separate. Both sides of a funding move are one group. A **page** batches complete saves for delivery. Page boundaries carry no financial meaning.

Reuse today's server order of budget incarnation, accepted version, save ordinal and operation ordinal. The last **accepted** valid scalar write to the same identity wins. A stale prepare, retry, device timestamp or notification has no priority. Two purchases with distinct IDs both survive. Two relative moves both execute. If the user overspends, display the outcome. Never invent a balancing transaction, choose a budget plan, deduplicate by similarity or launch a sync review.

### The implementation contract

These proposed types describe which information each step owns.

```text
author(input, displayed identities, fixed context) -> Save
execute(parent, Save, reversal evidence)           -> Execution
apply(parent, Execution.forward)                  -> next state
calculate(next state, explicit calendar context)  -> views

Save       = id, schema, groups in authored order
Group      = ordinal, operation, explicit targets, required dependencies
Execution  = parent, save id, ordered group results
Result     = applied(writes) | superseded(reason, blockers)
Write      = typed target, value before, value after, previous writer, new writer
```

Only authoring may consult a clock, allocate identities, read a provider, select rows from a search, run a suggestion or ask for ordinary edit approval. Capture the chosen IDs, dates, rounding, fixed inputs and amounts once. A move captures its two endpoints and amount. An absolute assignment captures the chosen value. An automatically suggested plan captures the approved allocations. No replay reruns today's suggestion.

Use one private write interface inside core. Domain code reads a view and stages typed changes through it. A staged group sees prior groups. A failed group rolls back its own staged writes. A dependent group cannot run if its prerequisite failed. Put inseparable changes in one group at authoring. A save commits all its results together. A local input error rejects the save before publication. The later supersession rule applies to a previously valid action whose recorded precondition ceased to hold.

The write interface reads the old value and effective prior owner **before the first write**, including any enclosing row owner. It records even equal-value decisions. It uses the same mechanical set, clear, insert, delete, link and order primitives as the receiving client. Finalize the group with all secondary writes included. Normalize multiple writes to one target within a group to first-before and final-after. Detect duplicate IDs and parent/child overlap. Preserve ordering between groups. No unseen mutation is allowed during normalization, validation, persistence or rendering.

Emit the forward values, private before-values, changed rows, affected calculation keys, owner changes, movement entries and trace from this one execution. A superseded group has an outcome and no writes. A successful equal-value set claims ownership and has zero monetary delta. A form with no decisions has no save. Keep a compact encrypted local recovery record of displaced decisions, separate from ordinary Undo eligibility and redacted diagnostics.

### What crosses the network

Use the existing exact-parent check at both prepare and commit to send the **resolved sparse writes** for that parent. This is the one deliberate change to the encrypted page format. Today a reader can rerun posting, replacement and funding logic from the action. With resolved writes, a newer build need never decide again what an old accepted command meant. An offline queue still retains the original command because it may have to execute on a new parent.

For example, clearing a leg transmits the leg identity and generation, status decision, necessary evidence changes and ownership, with the save ID and ordinal. It carries no unrelated memo, payee, amount or whole transaction. Creating a record carries its initial data. A movement carries the final values of both assignment cells together and its actual history delta. A prepared page is usable only on its exact parent. A stale attempt can never install its absolute values on a different parent.

Keep the stable edit proof bound to the immutable authored save, including an Undo target if present. Bind the execution to the exact authenticated parent, save IDs, ordinals and encrypted bytes in the frozen attempt. An edit proof identifies the request. A matching attempt receipt identifies which execution won. A duplicate ID on another installation proves neither its predecessor nor the correctness of this installation's predicted inverse.

Receivers authenticate and check the chain, identities, formats, groups, bounds, references and resulting invariants. Apply forward writes with the same primitive used to stage them locally. Reject malformed data atomically. No incoming page authors an edit, checks the sender's Undo stack, runs a scheduler or guesses intent. A checkpoint contains the resulting state, owners, generations and deletion evidence required for equivalent future behavior. Permitted checkpoint and delta publications must produce identical results.

This choice adds a format migration and can enlarge high-fanout operations such as category replacement. Measure it before activation. Use the existing complete-checkpoint path when a sparse page would be larger and a checkpoint fits. Split only between saves. Preflight the largest supported single save and recovery data against actual limits. No second cloud log, server financial code or perpetual writer switch is needed. The shared primitive must demonstrate equivalence before the new format ships.

The confirmed bugs can be fixed inside Rust while keeping today's delivery protocol. The separate reason for changing the page format is to end the requirement that every future app reproduce every past business rule. Prove that benefit by changing a test-only authoring rule in a newer build and loading an older committed page with the old command handler absent. If the new representation fails the size, compatibility or correctness gates, stop the format rollout. The Rust corrections stand independently.

## Rules the Rust engine owns

### Every writer goes through the same path

Start with [the command registry and Step inputs](../../../crates/urbudget-core/src/commands.rs), then enumerate each nested workflow and loan method, every direct [Store entry](../../../crates/urbudget-core/src/store.rs), [service entry](../../../crates/urbudget-services/src/runtime.rs) and caller. Record their membership in an exhaustive Rust enum with a test case per variant. Require every store entry to be classified as a domain edit, verified receive, migration, explicit budget replacement or local-only metadata. Ban a default generic records writer for new edits.

| Family | Required input and indivisible effects |
| --- | --- |
| Transaction, split, transfer, clearing, reconciliation | Stable transaction, split and account-leg identities. Touched scalars, explicit removals, membership and route requirements. Link statement or import evidence to the exact leg generation. A status shortcut uses the same writer with an indexed single-row view. |
| Assignment, move, Quick Assign, target, income, month note | Category and effective month, field or explicit allocation list. Distinguish set, increment, clear and relative move. Derive progress, reserves and Ready to Assign. Keep an approved multi-cell redistribution atomic. |
| Accounts, payment categories, categories, subcategories, replacement | Record identities, changed fields, links and order. A replacement consumes the current source and changes every required reference and assignment together. Capture each previous owner during execution. |
| Bank, SMS, investments, holdings and manual entries | Preserve provider and account scoped identity, claim, chosen leg, provenance and explicit unmatch. The same provider occurrence is idempotent. Ambiguous similarity alone changes no existing posting. Independent manual entries remain distinct. |
| Schedules, loans, card payments and reimbursements | Stable occurrence or action ID, selected postings, allocation and linked records. Apply generated rows and required progress together. Never advance a schedule twice or detach money from a shared deposit. |
| Payees, rules, settings, plans and extensions | Typed field presence and keyed ordering. Preserve unknown data on untouched records and fields omitted by light views. Separate local settings from budget facts. |
| Bulk actions, widgets, assistant approvals and recovery | Materialize selected IDs once. Use the same groups and request identities as the ordinary editor. Recovery retries the original save where available. A blanket diff of a saved screen cannot authorize edits. |
| Creation, clone, restore, adoption, import of a whole budget, detach and deletion | Explicit lifecycle operations with identity, expected state and backup rules. A new incarnation fences old saves, requests and history. A replacement within an existing budget needs the expected parent and full retained data. Never publish a replacement to repair an ordinary edit. |

Use the same executor for local-only budgets. Local commitment finalizes their execution immediately. Linking later starts from a verified checkpoint. A preview uses a disposable view without queue, history or receipt effects. Keep expected-token checks for stale UI drafts and preserve the user's entered changes during refresh. Sync remains automatic.

### Complete groups without financial guesswork

**Posting changes.** Separate written fields from required facts. A source-only edit does not own the destination. A conversion declares the form, endpoint roles and required split structure together. Validate the proposed change against current endpoints, account classes, generations and split membership in a scratch group. Preserve compatible independent changes. If peers changed a required fact and the composed posting would be invalid, the incompatible later group becomes `superseded(route_changed)`. Keep the last valid posting and any independent memo. Never fabricate a split or reset the other endpoint. When both edits are valid writes to the same scalar, normal server order still applies.

**References.** Store minimum dependency definitions for a valid independent creation. Follow required links to closure, including the card's single payment category. Reuse a valid newer link. If creation was undone first and a still-valid independent purchase needs the retired card, restore the allowed card and link together without prior assignments, unrelated ledger entries or old balances. If the purchase arrived first, the Undo cannot delete a referenced account. Require identity and retirement evidence. An old field edit must never resurrect a deleted transaction or retarget a newly created generation. Preserve explicit destructive lifecycle boundaries.

**Limits.** Separate known stale prerequisites from arithmetic, integrity and storage failures. Specify a deterministic outcome for every supported pair of valid operations. For example, a concurrent edit that consumes the remaining numeric or collection capacity can supersede a bounded operation only under an explicit tested rule with a recoverable original. An unexpectedly invalid result, missing required proof, unsupported format, disk failure or corrupt page cannot become a successful skip. Preserve data, leave the cursor unchanged and report a specific reason. Retry transient failures automatically. Do not loop a permanent failure on every WebSocket event.

**Budget calculations.** Keep [ledger expansion](../../../crates/urbudget-core/src/ledger.rs), [monthly calculations](../../../crates/urbudget-core/src/engine.rs) and [targets](../../../crates/urbudget-core/src/targets.rs) as pure reads of committed or projected facts, with integer money and an explicit [calendar context](../../../crates/urbudget-core/src/calendar.rs). Audit every mutation in financial normalization, posting evidence, linked loans, subcategory settlement and schedule progression. Move persisted consequences into their owning group. Read-time code may derive summaries but cannot silently fix saved rows. A cache is keyed by budget identity, local revision, projection and calculation context. Verify cached and partial reads against fresh full calculations, including month transitions and an earlier transaction changing future months. Preserve existing accounting rules throughout this migration.

**Movement history.** Keep the author's approval, date and chosen value as metadata. Compute changes from execution in cents. Starting at $100, two successive absolute assignments to $130 and $120 record +$30 and −$10. Use stable save and operation identities for entries. An accepted reversal creates a compensating entry for what actually changed. A withdrawn unpublished pair leaves no permanent movement. A rejected attempt contributes no history. Do not fabricate a correction to legacy history without proof of its predecessor.

## Undo, Redo and delivery

**An Undo is a new request referencing a save ID.** It cannot carry yesterday's inverse as the instruction to execute. Save the actual before-values and ownership of an execution locally with its attempt. Promote them only with the matching receipt. A target earlier in the same tentative sequence uses that sequence's execution. If that sequence loses the race, discard all predictions and resolve both commands again in order.

| Evidence at the time of delivery | Required transition |
| --- | --- |
| Local unfrozen tail, no dependent save or outstanding attempt | Withdraw atomically on Undo. Retain the original typed action for Redo. No server receipt is due for a withdrawn save. |
| Prepared, timed out, disconnected or response missing | Keep immutable request bytes and evidence. Persist the Undo reference behind the frozen prefix. Show the provisional result. Check or retry the same request until its outcome is known. |
| Definitively rejected, with proof that the save was never accepted elsewhere | Unfreeze. Cancel an isolated target and Undo pair together if no other save relies on them. Otherwise execute all remaining requests in order on the latest verified base, rebuilding their entire effects. |
| Receipt verified for this attempt | Atomically install the accepted effects and reversal evidence, retire exactly its prefix and project the suffix. If an earlier version is missing, pin evidence and close the gap first. |
| Another attempt accepted the same authored save | Verify stable proof, order and identity. Fetch the actual accepted page and predecessor when available. Never promote a different attempt's before-values. Retire the duplicate only against verified receipt evidence. |
| Target already superseded or a later writer owns a required target | Produce a reasoned no-write result for that group. Preserve independent eligible groups. A suppressed write acquires no ownership. |
| Legacy or restored copy has an authenticated target receipt but no provable reversal after compaction | Protect the newer state, retain the unfulfilled request in local recovery and record `unproven_predecessor`. Never synthesize amounts. This is a compatibility limit to count in migration tests, never an acceptable result for a normal new-format restart. |

A lost response is not proof of rejection. Checking that an ID is absent while a lease can still commit is also insufficient. Resolve the original attempt first. A receipt contradiction or missing authentication is an integrity failure.

For the reported $100 case, A's $20 move leaves $80. If B can withdraw the interrupted $10 move and its Undo, the result remains $80. If B must publish both, its move executes from $80 to $70 and Undo goes from $70 back to $80. If B actually committed first, a later A write to either cell guards the entire move against Undo. All three histories conserve the total. The last history intentionally retains B's move when removing it would overwrite a later decision.

### Eligibility and retention

1. Evaluate all Undo guards against the same parent. Check exact last-writer identity, entity generation, dependent references and membership. Test even equal writes and changes away and back. Value equality is never sufficient.
2. For repeated or overlapping writes within one save, connect groups sharing a written target or required rollback dependency. Undo each connected component in reverse order using first-before and final-after. Reverse a funding move as one unit. Keep a separate memo eligible. Do not merge independent changes merely because they share a transaction ID.
3. An Undo is itself a writer. Track the exact owner it displaced in its local reversal evidence. Allow a second local Undo to follow a proven uninterrupted chain of its own reversals. Keep the real latest writer for all other devices. A foreign edit, including an identical set, breaks that chain. Test two Undos and two Redos with and without an intervening writer.
4. Redo of a withdrawn action authors the original typed decision with a fresh save ID, preserving required entity identities and checking deletion generations. A relative move remains relative. Redo of a published reversal reverses only what that Undo changed, subject to the same guards. A no-write Undo cannot grant Redo rights.
5. Retain the bounded per-budget history policy. Persist reversal data while reachable from an active history entry, pending Undo or Redo, frozen attempt or unresolved receipt gap, across restart and checkpoint rotation. A diagnostic ring is never the data source for Undo. Collect unreachable evidence only after the transition commits. Clear or isolate history on replacement, logout and incarnation changes. Other installations need no private Undo stack.

**Policy choices proposed here.** The earlier review treated `freeze-replace` and `redo-move` as stronger expectations. Adopt both for unpublished work. Cancel an isolated rejected replacement plus Undo. Redo a withdrawn move as a new relative move. Keep the stricter later-writer protection for already published work. These decisions are distinct from the confirmed regressions.

## Persistence, hosts and operations

Keep a single confirmed base with its cursor and writers, an ordered pending queue, and at most one immutable in-flight prefix per budget. The visible budget is the confirmed base plus the pending saves exactly once. Store the visible rows for speed. Verify that they can be rebuilt. Never add the frozen prefix twice or use the visible rows as the next confirmed base. Ordinary appends execute against the current indexed projection. Recompute pending work only when the base changes or verified recovery requires it.

| Transaction | Durable changes that belong together |
| --- | --- |
| Local save | Expected local revision check, deduplicated request ID and result, original save when linked, projected rows, history references, provisional effects and new token. Wake delivery after commit. |
| Freeze | Compare local token and confirmed cursor, persist prefix bounds, exact parent, bytes, attempt ID, effect evidence and proof mapping before network I/O. Permit subsequent edits in the suffix. |
| Resolve or receive | Verify and stage off-lock. Recheck budget identity, cursor and pending revision at commit. Install verified state, owners, receipt decisions, reversal pins, outcome labels, remaining projection and token together. A race restages against the latest suffix. |
| Restart | Reopen durable state, resolve uncertain attempts, close gaps and resume. A read, receive or cache rebuild never enqueues work. |

Use the existing [SQLite delivery store](../../../crates/urbudget-core/src/sync_storage.rs), [publication service](../../../crates/urbudget-services/src/cloud/v2.rs) and [reader](../../../crates/urbudget-services/src/cloud/v2/read.rs). Serialize commits per budget across background and foreground writers through SQLite revision checks. No network wait holds the write lock. WebSocket, startup, resume, periodic catch-up, local commit and reconnect all wake the same bounded loop. Coalesce concurrent wakes and check again before going idle. Missed or duplicate wakes change latency only.

The budget database and [installation delivery catalog](../../../crates/urbudget-core/src/budgets.rs) are separate stores. Preserve their restartable handoff. Freeze in the budget first, reserve the installation sequence in the catalog, send, durably record the verified receipt in the catalog, acknowledge in the budget, then complete the catalog slot. Each transition can resume using the same operation ID and digest. A gap can defer installing a confirmed head while retaining receipt evidence. Never require a transaction spanning both files. Prepare and validate the candidate before occupying the shared delivery slot. Once an uncertain slot resolves, give other budgets a turn even if this budget needs more work.

Define the service response once in Rust. Generate or contract-test [Swift](../../../ios/UrBudget/Core/NativeCore.swift), [Kotlin](../../../android/app/src/main/java/app/urbudget/nativeapp/NativeServices.kt) and [Tauri](../../../desktop/src-tauri/src/lib.rs) against the same fixtures. Presence of `ok`, including `false` or `null`, means success. Return structured errors and budget identity, token, changed and replaced metadata where applicable. Keep initialization and pure calculation codecs explicit. A write has a caller-stable request ID scoped to the budget and incarnation. Same ID and input returns the existing outcome before applying the stale-token check. Different input under that ID fails. After an interrupted reply, reload by request ID and refresh the latest view. Keep deduplication evidence through the supported retry lifetime and reject expired requests before execution. Never issue a fresh purchase on a decoding error.

One redacted lookup by save ID must explain origin class, provisional or accepted position, attempt status, group outcomes, target counts, distinct previous writers, current writers, blockers and next automatic step. Use [the existing tool](../../../web/scripts/sync-v2-state.mjs). No names, values, free text, raw paths or command payloads in diagnostic output. Keep abandoned attempts distinguishable from final outcomes.

Future shared budgets use the same order per incarnation, with author identity separate from installation and save identity. Service authorization must be checked at commit as well as prepare. Sharing still requires its own membership, revocation, key distribution and trust design. An encrypted ordering service cannot certify financial intent. This implementation should leave room for sharing without enabling it.

## Implementation sequence and stop conditions

Deliver one cutover with independently testable milestones. Keep the new path isolated until complete. Never dual-publish. Comparison runs may execute both implementations on disposable state.

| Order | Change | Exit evidence |
| --- | --- | --- |
| 1. Pin the baseline | Capture the exact Rust, native, web and Worker source tree and tool versions. Move the 19 review cases and standalone reproduction into maintained tests. Inventory every writer, lifecycle operation and host call. | Demonstrate the current failures and controls. Reclassify a moving failure only after a real rerun. Establish size, memory, latency and queue baselines. |
| 2. Prove the difficult path first | Build one vertical slice through funding set, move, Undo and a memo. Use the same recording primitive for local, exact-parent publication, receive and checkpoint. Include the real SQLite receipt transitions. | All three interruption orders, cancellation and lost reply pass across restart. Accepted movement totals and guards match an independent model. Measure a large replacement and largest supported save before committing to the wire layout. |
| 3. Close the writer boundary | Move posting, dependencies, status, assignments, account links and category replacement first. Then convert **all** remaining families in the table, including hidden side effects and fast paths. Keep the existing pure readers. | An unclassified writer cannot compile or pass the registry test. No ordinary mutation uses a whole-budget diff or bypasses execution. Projection, calculations and all review cases pass. |
| 4. Finish delivery and hosts | Complete history retention, compaction, restoration, redacted diagnostics, native reply and retry contracts. Add reader support, protocol fences and the upgrade path below. | Finite fault matrix, generated histories, migration fixtures and real host journeys pass on the same revision. No production activation. |
| 5. Remove competing paths and qualify | Remove reconstruction and unguarded edit APIs, isolate legacy readers, update [the engine guide](../../RUST-ENGINE.md) and protocol, integrate blocking CI and rehearse staging rollback. | [Acceptance gates](acceptance.md) pass, all exceptions documented, and release evidence names the actual artifacts. Production activation remains a separate decision. |

### Migration and deletion list

- Preserve current save versions 1–5, envelope versions 6–9, SQLite ordered-writer floor 12 and legacy checkpoint semantics as **inputs**. Reserve new identifiers after checking the pinned tree. Separate the cloud format capability, SQLite writer floor and budget content schema. A new journal does not by itself change accounting data.
- Ship readers, compatible recovery and the server fence first. Extend both [manifest parsing](../../../web/src/sync-v2/protocol.ts) and [the transactional decision](../../../web/src/sync-v2/repository.ts). Use one capability table for the new delta, checkpoint and lifecycle writers. Atomically promote an eligible budget with an exact-parent checkpoint and a monotonic format floor. Deltas, snapshots, restores, trash, purge and competing old prepared writes must all obey the floor at commit. An old app retains its queue and requires an upgrade. There is no silent fallback to a legacy writer.
- Back up before local migration. Resolve existing unknown attempts with their original bytes and receipt rules before translation. Preserve original IDs and proofs for provably equivalent pending work using a versioned adapter. Replay old accepted pages with pinned old semantics. Never infer an equal edit omitted by an old writer or execute an obsolete inverse on a new parent. Unsupported, ambiguous or unprovable legacy data stays recoverable. Do not activate a cohort with unexplained pending work.
- For an existing suspect budget, verify a copy against available checkpoints, receipts, history and independent evidence before migration. Convergence alone cannot prove historical amounts. No automated balance rewrite can reconstruct an intention that was never recorded.
- Remove the ordinary `CommandWrites::Records` fallback, patch-emptiness test for intent, inverse path matching, predicted trace targets, second movement calculator and direct production edit bypasses. Keep patches for UI and storage output. Restrict whole-state changes to explicit lifecycle operations. Retain only isolated historical decoders and migration fixtures. The old interactive merge implementation is already test-gated. Remove obsolete expectations from active behavior docs and qualify current behavior with current tests.
- Turn off new conversions to halt expansion. Pause publication separately if correctness is at risk. Preserve queued saves, receipts and supported readers. Recover with a compatible build. Never downgrade a promoted head. Test rollback before enabling live notifications.

**Definition of complete.** A developer can explain any supported edit from its original request to its final effect, including why it was superseded, without consulting the UI that issued it. All supported writers meet that standard. A new feature using existing write primitives requires no new sync rules. Acceptance depends on demonstrable outcomes across failures and platforms.
