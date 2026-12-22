# Simple sync for UrBudget

[Implementation status, tests and remaining limits](2026-12-21-simple-sync-results.md) · [Protocol and diagnostics](../../web/SYNC_V2.md#what-each-encrypted-update-contains)

Implementation plan · 21 December 2026 · Based on the working tree at `fd2641fd` · [Evidence from the last review](2026-12-21-ordered-edits-review/README.md)

**One budgeting engine. One ordered list of encrypted edits per budget.** The database assigns the order. A WebSocket tells devices that more edits are available. Every device uses the same Rust function to apply them. A device that has never been connected can still edit its own budget.

```text
User saves → engine records the exact edit locally → send encrypted edit
                                                              ↓
                                            database appends it once
                                                              ↓
All devices apply in order ← fetch missing edits ← WebSocket notification
```

The sender sees its own work immediately. It follows the same committed order as everyone else, including when another device got to the database first.

For example, both devices have applied edit 40. The phone clears a purchase offline. The laptop edits its memo and the database assigns 41. The phone reconnects and its clear becomes 42. The phone applies 41 and 42 to its confirmed state and removes its local copy of 42 from the queue. The laptop fetches 42. **Both devices have the new memo and the clear.** If both had set the memo, the value at 42 would win.

**There is no sync decision about money.** An edit can clear a purchase, insert a line or record a payment. Transport sees an ID and bytes. It has no function for combining transactions, choosing a bank match, validating a balance, asking for review or interpreting why an edit happened. A new financial feature should require zero changes to sync.

## Where to cut

The current [editor command](../../crates/urbudget-core/src/commands.rs#L137) accepts a transaction and can decide to schedule it using a date. The [store](../../crates/urbudget-core/src/store.rs#L766) can reconstruct changes after saving. [Replay](../../crates/urbudget-core/src/sync_merge/ordered.rs#L35) rebuilds prior and authored budgets and compares them with the server copy. [Protocol 1](../../crates/urbudget-services/src/cloud/sync.rs#L442) and [protocol 2](../../crates/urbudget-services/src/cloud/v2.rs#L2591) both call it. Adding another description of changed fields to that upload would leave this behavior intact.

| Keep | Replace or remove |
| --- | --- |
| Existing financial rules, local validation and previews, SQLite, native engine bridges, UI patches and normal editor safeguards | Whole-record updates as the input for ordinary edits, financial decisions in sync, deriving an instruction by comparing saved budgets |
| Account authentication, encryption, device registration, access checks, account recovery, budget lifecycle, catalog and [live notification service](../../web/src/sync-v2/live.ts#L45) | Uploading a replacement budget on each save, fetching the latest full copy to merge it, retrying a financial decision after a version race |
| Backups and encrypted checkpoints for opening a budget, recovery and cutting down history | Using a checkpoint as an everyday write, keeping two writable protocols for one converted budget, any manual sync conflict flow |

Replace the content path outright. Reuse the existing account and delivery infrastructure. No new sync service, distributed lock, per-field clocks or conflict screen.

## 1. Define the smallest edit that means what the user did

Three concepts must stay separate.

- **An edit** targets the smallest independently writable value. Changing a memo sends only that memo. An explicitly cleared value such as an empty memo differs from an omitted field.
- **An action** contains the edits that must succeed together. One Save, one SQLite commit, one Undo, one durable action ID, one position in the server order. Independent edits inside the action still have separate targets. A linked payment cannot appear half applied.
- **A network request** may carry several actions for efficiency. Grouping, splitting or retrying requests must never change the result or turn them into a single last-writer-wins record.

For example, the complete financial content of a clear is one typed operation. Only the clients see this plaintext.

```json
{
  "version": 1,
  "actionId": "action-78",
  "edits": [
    { "type": "SetCleared", "legId": "leg-42", "generation": "g7", "value": true }
  ]
}
```

There is no transaction amount, payee, memo, full row, previous budget, calculated balance or guessed reason. Creating a record supplies its initial values. Editing an existing record never resends the creation.

### Edit inventory

| User action | What the engine records | What the engine derives or leaves alone |
| --- | --- | --- |
| Create a purchase, duplicate it, delete or restore it | Fresh transaction and line IDs for creations. Delete targets one identity. Restore explicitly references the deletion. | Identical purchases with distinct IDs both count. An old field edit cannot recreate a deleted purchase. |
| Edit payee, memo, date, flag or other scalar | One typed set or clear per touched property and record ID | All untouched properties, even ones that changed while the form was open |
| Change category, amount or order, add or remove a split | Target a permanent line ID. Insert with a fresh ID and a neighboring ID. Move by ID. Remove by ID. | Sum signed amounts to obtain the total. Reordering does not rewrite money. A missing neighbor has a fixed placement rule. |
| Set a total and redistribute it | One balanced allocation over explicit member IDs and amounts with its membership requirement | Preserve unrelated labels and destinations. Never infer redistribution from a changed total. |
| Move money between accounts | Identify the source leg or the particular destination leg. Carry the valid companion endpoint only for a coupled routing change. | Other destinations, spending lines, memos and amounts stay independent. |
| Clear, unclear or reconcile | Set the manual decision for one account leg and generation. A reconciliation records its specific evidence and scope. | A memo or equivalent account move cannot issue an implicit unclear. |
| Import, match or unmatch | Capture stable account-scoped bank identity, imported aliases, claim ID and eligible leg. Withdrawal targets the claim it withdraws. | Derive the current owner, duplicate lookup and inferred clearing. Keep independently entered purchases. |
| Assign funds, move funds, change targets or income | A set uses category and month or owner, effective month and property. A deliberate increment is a signed change. A funding move records both legs together. | Available money, target progress and suggested funding are calculated. An increment and a replacement have different meanings. |
| Create or change accounts, rules, categories, payees, plans or settings | Stable record ID and touched fields. Explicit parent changes and keyed ordering. | Preserve extensions and unrelated children. Device-only preferences stay local. |
| Schedule, auto-post, import messages or run automations | Explicit occurrence or provider identity, finalized values, dates and IDs. A repeated delivery of the same occurrence is one posting. | Receiving an action never runs today's scheduler, parser, network call or suggestion logic again. |
| Card payment, reimbursement, loan, holding or investment operation | A typed action includes the linked IDs and all inseparable entries, amounts and allocations. | Recompute balances, coverage and reports. Never sync the resulting summary. |
| Bulk edit or import | Exact selected IDs and edits. Preserve any required all-or-nothing boundary. | Never rerun a search on another device to choose what was selected. |

Give **every** line an ID before it is editable, including one-line purchases, identical historical rows, templates and split-transfer legs. Converting an ordinary purchase into a split keeps its original line ID. Never identify a line by its position, amount or category during normal editing. A copied purchase gets fresh IDs and no inherited bank ownership.

### One implementation in the budgeting engine

```text
author(user input, displayed record identity) → immutable Action
apply(current engine state, Action)            → updated state and affected IDs
view(updated state)                            → UI patch and totals
```

Only the originating device runs `author`. It resolves dates, generated IDs, workflow selections, approvals, rounding and any external inputs once. Existing forms supply touched controls and explicit insert, delete or move events. A stale form never repopulates untouched fields from its old copy. Keep expected-token checks for local drafts. A preview or canceled editor produces no action.

Use the same deterministic `apply` for local saves, received edits, pending work and recovery. It cannot read the clock, generate another identity, contact a service, ask a question or produce another outgoing action. Keep one implementation of each financial rule in the relevant core module. Existing UI patches remain an output optimization.

**Do not put the current generic command strings directly on the wire.** Several [current commands](../../crates/urbudget-core/src/commands.rs#L124) consume a whole row or current date. Sending those inputs would reproduce the same problems.

### Rules required of the engine, even with sync removed

Test these by feeding actions to an offline instance of the engine in a chosen order. The transport never branches on these cases.

1. Later database order wins for writes to the same value. Different fields and IDs survive together. Insertions add their own lines. An explicit redistribution whose required members have disappeared cannot delete new lines to make itself fit. Bind a precondition only to the fields it protects. A stale category target, for example, cannot suppress an independent memo edit in the same Save.
2. A delete makes the old identity inactive. Stale writes against it have no effect. A genuine restore starts a new generation. An independently saved purchase remains a purchase.
3. An account move starts a new leg generation. Give equivalent moves a common identity based on the leg, previous generation and destination. Moving away and back creates a different generation. A clear targets only the generation it actually described.
4. A transfer must have a valid route. If two individually valid endpoint changes would create a self-transfer, use the later action's valid endpoint pair for that route. For a shared source, check all affected legs together. If no valid combination exists, retain the last valid route and preserve the incompatible action in recovery. Never rewrite unrelated amounts or stall the next purchase.
5. Retain bank claims and explicit withdrawals as facts. The most recent eligible claim owns the bank identity. A temporary invalid candidate cannot erase an earlier valid claim. Compute inferred clearing and the duplicate index from the same ownership result. A manual status decision stays separate.
6. A well-formed action whose target has become inapplicable must have a defined engine outcome. For an indivisible action, preserve the prior valid state and retain the displaced action for recovery. Never silently apply half of it. Distinguish this from unreadable data, incompatible versions and internal errors, which must never be acknowledged as successfully applied.

These are the rules the app needs if two actions happen sequentially on one device. They must not become a second set of “remote” rules.

## 2. The entire delivery contract

Use the existing Worker and D1. Keep financial data encrypted with the existing client-side key infrastructure. The following names are proposed, separate from the account protocol version.

| Interface | Contract |
| --- | --- |
| `POST /budgets/{id}/actions` | Append one immutable encrypted action. Return its action ID and server sequence. No expected content version for an ordinary edit. |
| `GET /budgets/{id}/actions?after=N` | Return a contiguous ascending page after N and the committed high-water mark. If older history was compacted, provide the checkpoint reference and its exact sequence. |
| Existing authenticated WebSocket | After commit, notify authorized devices that the catalog advanced. Use the existing catalog to identify changed budgets. A missing, duplicated, delayed or reordered notification has no effect on correctness. |

Use one cursor per **budget incarnation** for edits. The existing account catalog cursor discovers changed budgets. Advancing the catalog must never mark financial edits as applied. Preserve the existing identity checks for account, key generation, epoch, budget and incarnation. Design the sequence around the budget so future authorized members share one order. A device or person identifies the author for attribution and authorization only.

### Database append

Add a migration alongside [the current D1 schema](../../web/migrations/0012_sync_v2.sql). Keep the stream head and checkpoint position separately from the existing catalog event cursor. Store each sequence, action ID, author, format, payload identity and encrypted bytes or immutable object reference. Enforce uniqueness of both sequence and action ID within the stream.

In one database transaction, check write access and active generation, deduplicate, allocate the next sequence, insert the action, advance the head and record one catalog event. Reuse [the post-commit notification path](../../web/src/sync-v2/live.ts#L45). Concurrent appends must be serialized by the database. Never read a maximum into Worker memory and increment it there.

Retrying the same ID with the original bytes returns the original sequence. Reusing an ID for different bytes is an error. Retain that receipt information after payload compaction for the life of the incarnation. A dropped response must never create another purchase. Keep small ciphertext inline. For large imports, stage one immutable encrypted object using the existing object infrastructure and commit its reference only when complete. No partial import becomes visible.

### Device storage and replay

Keep three durable items in the budget's SQLite file. The displayed budget can be rebuilt from the first two.

1. The engine state through contiguous server sequence N, including stable identities and facts needed for later actions.
2. The ordered local actions that have yet to be incorporated into that state. Distinguish definitely unsent actions from those handed to the network. Persist the exact sealed request before the first attempt. An offline or locked save must remain durable before it can be sent.
3. The local action history needed for Undo and recovery. Retain existing backup safeguards. Undo history never drives delivery.

```text
local save     author once → apply immediately → commit edit and local view together
send           take oldest ready action → append using its permanent ID
receive        read after N → apply each contiguous action to confirmed state
               remove matching local IDs → apply remaining local actions in order
               commit state, cursor, remaining queue and displayed changes together
```

A receipt acknowledges delivery. It does not prove the device has applied every preceding edit. A response for sequence 12 while the device is at 10 must still fetch 11. Do not double-apply the sender's action by replaying it over its optimistic result. The local projection always starts from confirmed state. Rebuild only affected records where possible, with full sequential replay as the correctness oracle. Never clone the entire budget for every queued edit.

One native coordinator serializes the local commits for a budget. Network waits do not hold the editor or database lock. Re-read the current queue when committing a downloaded page so a save made in flight survives. Local save, app start, resume, reconnect, socket hints and periodic HTTP catch-up wake the same loop. The server can acknowledge an append even when no socket is open. No manual Sync or Review step.

### Undo and recovery

- **Definitely unsent** — remove the actual last undoable local action by ID and rebuild the affected view. Two Undos remove two actions regardless of budget revision gaps. There is no inverse to upload.
- **Sent or accepted** — settle an unknown outcome using the same action ID. An Undo after handoff is a new engine action targeting the original effect. For a scalar, guard the inverse with the last action that wrote that value so Undo cannot erase another device's later change. Use the corresponding action-specific inverse for linked edits. Redo is a fresh action.
- **Reconnect after compaction** — resolve uncertain local IDs against retained receipts. Load the confirmed checkpoint, retire only IDs it covers, fetch the remaining tail, then overlay genuinely pending edits. Checkpoints must preserve the identities, generation guards, claim evidence, delete markers and Undo provenance needed for equivalent replay.
- **Corrupt or unsupported content** — retain the last verified state and all pending data. Retry or reload from a verified checkpoint. Never skip a sequence or claim the device is up to date. Authentication and required software upgrades remain distinct from financial review.

Publish checkpoints only from confirmed state at an exact sequence. A checkpoint is an optimization. Start with the initial checkpoint and an uncompacted log in development. Prove restart, restore, concurrent publication and old-device catch-up before enabling pruning. Ordinary edits must never wait for checkpoint creation.

## 3. Build order and exit criteria

Deliver behind a new per-budget content format. Keep production writes on their existing format during development. A converted budget has exactly one writable path. No dual publishing or fallback to the old merger.

### Phase 1 · Prove one real action end to end

Start with **clearing a purchase** and the independent memo edit above. Add the versioned action types and application function in `urbudget-core`, an action queue in the real SQLite store, a minimal append/read implementation on the local Worker and a native service client. Use the existing [multi-process harness](../../web/scripts/sync-v2-checks.mjs). Exercise an actual editor and a second device. Keep this development-only until every writer is covered.

**Exit test.** A clears a purchase while B edits its memo. Inspect the decrypted test action, verify it contains only the leg, generation and decision, and verify both changes in either server order. Kill the publisher after the database commit, lose the socket event and restart it. Require one stored action for the clear, the exact final result, empty queues and no echo. Demonstrate that the Worker and delivery loop also transport arbitrary test bytes without knowing a financial type.

### Phase 2 · Move every writer to the same engine contract

Use [commands](../../crates/urbudget-core/src/commands.rs#L97), workflows, loan writers, the [runtime](../../crates/urbudget-services/src/runtime.rs), [history](../../crates/urbudget-services/src/edit_history.rs) and [store](../../crates/urbudget-core/src/store.rs#L728) to inventory **every** durable writer, including direct saves and background work. Build one table mapping each writer to its typed actions, affected IDs, Undo and executable fixture. Convert in this order.

1. Transactions, ordinary and split lines, routes, clear/reconcile and bank ownership. Add tests for every failure in the review before changing the corresponding behavior.
2. Assignments, targets, income, categories, accounts, payees, rules, schedules and ordering.
3. Cards, loans, reimbursements, investments, imports, automation, assistant proposals, shortcuts and widgets. Include create, fresh start, restore and bulk operations as explicit boundaries.

For each writer, extract existing financial logic into the engine action implementation and route local edits through it. Remove duplicate mutation logic immediately. Allow whole-budget input only at explicit initialization, replacement and migration boundaries. Prevent a new ordinary writer from committing state without its action in the same transaction.

**Exit test.** Every registered writer has a successful fixture exercising capture, local apply, serialization, second-device apply, restart and Undo. Every platform's writable extension fields are accounted for. A list of method names alone cannot pass. Unrecognized data survives round trips. Unsupported writes fail before local commit.

### Phase 3 · Finish delivery and connect all platforms

Complete the local queue, atomic server log, bounded pages, receipt retry, checkpoints, access revocation and recovery described above. Keep the client delivery module independent of budget types. Its public input is a stream identity, a cursor and envelopes. An engine adapter owns decoding and applying financial actions. Add a build check preventing transport imports of financial modules or the old merger.

| Area | Work |
| --- | --- |
| Desktop, including macOS, Windows and Linux | Convert [steps](../../desktop/src/steps.ts), register forms, [budget state](../../desktop/src/useBudget.ts) and Tauri writes. Route [cloud wakeups](../../desktop/src/cloud.ts) to the native loop. |
| iPhone and iPad | Convert [BudgetStore](../../ios/UrBudget/Core/BudgetStore.swift#L882), editor and widget entry points. Use [SyncCoordinator](../../ios/UrBudget/Core/SyncCoordinator.swift) for lifecycle signals. |
| Android | Convert [BudgetRepository](../../android/app/src/main/java/app/urbudget/nativeapp/BudgetRepository.kt), [editor saves](../../android/app/src/main/java/app/urbudget/nativeapp/BudgetViewModel.kt#L742), quick entry and SMS imports. Route native wakeups through the same service. |
| Shared services and Worker | Replace content handling in [cloud](../../crates/urbudget-services/src/cloud/v2.rs) and [Worker routes](../../web/src/sync-v2/index.ts). Reuse [catalog and storage infrastructure](../../web/src/sync-v2/repository.ts), session checks and socket delivery. |

**Exit test.** The same input fixture on each host emits the same normalized action and visible result. A saved edit during an in-flight upload, multiple open windows, a foreground/background transition and automatic reconnect all preserve edits. A dropped socket is recoverable without touching a sync button. No application implements its own financial replay.

### Phase 4 · Convert existing budgets once

1. Ship readers and server fencing first. Use a storage capability and a content-format floor, independent of the WebSocket flag. Keep existing account consent, authentication and key-unlock behavior. Protocol 1 must complete its supported move before adopting the new content format.
2. Resolve any prepared legacy upload or unknown receipt. Back up and verify the original file. Build the initial checkpoint from the exact accepted version, with one shared mapping for all missing line and leg IDs. Preserve metadata, schedules, claims, assignments, targets and cleared balances.
3. Atomically install the initial checkpoint and writer fence **only if** that version and incarnation are still current. This is a one-time conversion check. A racing device adopts the winner's identity mapping. Fence legacy prepare, commit, restore and stale lifecycle writes, including requests already in flight.
4. Install checkpoint, cursor, mapping, local queue and format floor together in SQLite. Make interruption at every step restartable. A late device must import only verified unsent work, using its original binding and the shared mapping. The legacy reader is isolated from ordinary replay.
5. Older files may contain only a replacement snapshot or ambiguous line identities. A missing historical decision cannot be recovered with certainty. Never manufacture a financial edit from it. Preserve the complete original and queue, block that conversion while unsupported and add a tested migration path before expanding rollout. For a late device on an already converted budget, keep its unresolved work durable and visibly unsynced. Never overwrite the new stream, silently discard the old work or ask the user to pick a winner.

**Exit test.** Simulate old and new clients, offline return, simultaneous conversion, interrupted conversion, restore, trash, account reset, device removal and key changes. Verify exact financial facts, pending edits and backup readability before and after. No known unsupported migration case can be included in a rollout cohort.

### Phase 5 · Remove the old architecture and release

Remove `apply_ordered_edits`, the three-budget reducers under [sync_merge](../../crates/urbudget-core/src/sync_merge/ordered.rs), normal [snapshot-derived journals](../../crates/urbudget-core/src/ordered_edits.rs), duplicate net-change descriptions, review plumbing and per-save checkpoint publication from the converted path. Move only necessary legacy decoding into the migration boundary. Preserve independent local safeguards for editing reconciled entries. Retire the old writer after supported migration is complete.

**Exit test.** Run the new format with the old merger excluded from the build. Add an unrelated financial action without changing the Worker, transport, retry code, catalog or WebSocket. This is the architectural acceptance test.

## 4. Release gate

| Test | Required outcome |
| --- | --- |
| [All 23 expanded scenarios](2026-12-21-ordered-edits-review/run.mjs) and [original regressions](../../web/scripts/sync-v2-ordered.mjs) | Run on the replacement with live on and off, plus upgrade paths. Preserve every financial assertion. Replace legacy-specific SQLite probes with equivalent queue checks. |
| Split and route examples | $6 corrected to $16, $4 unchanged and $1 inserted gives $21. Two independent additions to $10 give $13.50. Category plus expansion gives $12.50 with Coffee and Dining. Conflicting endpoints settle to a valid route and the next purchase arrives. |
| Match, status and history | A withdrawn competitor leaves X matched, cleared and recognized on re-import. An equivalent move preserves the new clear. A stale clear cannot cross a genuine move. Two unpublished Undos preserve the other device's memo. |
| Generated histories | Generate independent, competing and linked actions on two to four devices. For a fixed server order, vary request grouping, network faults, delivery timing, checkpoints, restarts and app versions. Compare with sequential engine execution and independently asserted financial invariants. Save any failing seed as a regression. |
| Real persistence and delivery | Exercise [Worker tests](../../web/scripts/sync-v2-protocol.mjs) and [live clients](../../web/scripts/sync-v2-instances.mjs). Test duplicate requests, gaps, a commit with lost acknowledgement, storage failure, corrupt data, missing socket events and the sender's own echo. No duplicate effect, false clean state, partial action or silent loss. |
| Platform and scale | Run host suites and staging across supported desktop OSes, iPhone, iPad and Android, including physical phones. Measure bytes per ordinary edit, save-to-peer latency and reconnect time. Repeat the [10,000-transaction workload](2026-12-21-ordered-edits-review/replay.rs). A memo edit's wire size must be independent of budget size. |
| Rollout | Local fixtures → synthetic staging → internal opt-in budgets → small compatible cohorts → wider rollout. Test content migration and live notifications independently. Stop on incorrect financial output, stuck queues, duplicates or a compatibility failure. |

Use operational metrics such as queue age, applied-sequence lag, retry counts and checkpoint failures without financial content. If notification delivery fails, continue HTTP catch-up. If the new content path fails, pause new conversions, retain the log and local queue, and ship a compatible repair. Never point a converted budget back at a stale snapshot writer.

**Start with the clear-and-memo test in phase 1.** No further sync-specific exception should be added to make a financial test pass. The test must pass with the network removed as well as with real delivery.
