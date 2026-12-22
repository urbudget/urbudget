# UrBudget production readiness review

21 December 2026 · [Previous six phases](../follow-up/execution.md) · [Reproduction cases](cases.mjs) · [Runner](run.mjs)

**Hold real-time rollout.** A disconnected Undo can leave every device with the same incorrect allocations. Two combinations of individually valid edits can block the queue, including a subsequent unrelated purchase. The same engine results occurred in all four delivery configurations. These paths also run during ordinary sync with notifications disabled.

This review used the local working tree based on `fd2641fd`. The tree was being edited concurrently, including an active mobile service migration. Findings refer to the inspected builds. All accounts, budgets and network faults were synthetic and local. No deployment, production flag change or app implementation change was made for this review.

## Release blockers

### 1. Undo can restore an obsolete amount after an interrupted upload

Start with $100 in Dining. A moves $20 to Coffee. B moves $10 to Food. Hold B's commit after prepare, let A publish, then drop B's outgoing commit at the test proxy. B uses Undo before the next attempt. The original request is still frozen. The service must resolve it before publishing again.

| After delivery | Dining | Coffee | Food | Total assigned here |
| --- | ---: | ---: | ---: | ---: |
| Expected after only A's move remains | $80 | $20 | $0 | $100 |
| All three stores | $100 | $20 | $0 | $120 |

All three local queues drained and all three budgets matched. The extra $20 is an allocation error. No bank transaction created extra cash. When both moves went to Food, Undo erased A's entire $20 move while its history remained. In the memo variant it restored an empty string over A's memo. The no-competition control and ordinary concurrent moves passed.

**Cause.** [Local execution](../../../../crates/urbudget-core/src/ordered_edits.rs#L551) derives an inverse from the author's original budget. [Undo](../../../../crates/urbudget-core/src/store.rs#L1814) cannot withdraw a [frozen tail](../../../../crates/urbudget-core/src/ordered_edits.rs#L291), so it queues the inverse. When the original move later executes against A's version, it correctly moves $10 relative to $80. It owns the cells, so the [writer guard](../../../../crates/urbudget-core/src/ordered_edits/actions/owners.rs#L162) permits the old inverse to restore $100. Ownership proves who last wrote a field. It cannot establish which value preceded that write.

**Fix direction.** Keep the original ID and an Undo reference until the receipt is known. If the first request definitively failed and the pair is still an isolated unpublished tail, withdraw both together. Otherwise derive the inverse from the actual accepted predecessor and effects of that ID. Keep the ownership check against subsequent changes and keep both legs indivisible. Persist enough information for restart and compaction. Never discard an uncertain request. Cover both a drop before commit and a lost response after acceptance.

### 2. A transfer can block subsequent purchases in either order

Start with a checking-account purchase. A changes its source to an off-budget tracking account. B independently converts the original purchase into an on-budget transfer from checking to the card, with no splits. Both edits save locally. In **both upload orders**, the second store repeatedly reports that a transfer crossing the budget boundary needs a category or Unassigned split. An unrelated purchase then leaves **two queued edits**. The observer cannot receive the later purchase.

**Cause.** [Conversion](../../../../crates/urbudget-core/src/ordered_edits/actions/structural.rs#L207) owns splits and the destination. The source can still change separately. [Posting replay](../../../../crates/urbudget-core/src/ordered_edits/actions.rs#L1008) checks some conflicting forms but allows a crossing transfer with no category through to [final validation](../../../../crates/urbudget-core/src/domain.rs#L327).

**Fix direction.** The Rust posting command should capture and validate the source, destination, boundary and required splits together when changing form or route. A valid competing structural operation must yield a complete valid posting or a recorded superseded operation. Preserve independent edits. The transport must never choose a category. Keep final validation strict for unexpected failures.

### 3. A card purchase can lose the payment category it requires

A creates a credit card and syncs it. B records a purchase on that card offline. A undoes creation before seeing the purchase and uploads first. On B, the purchase and then an unrelated purchase remain queued with a missing payment category error. The opposite order passed because the existing purchase prevents removing the account.

**Cause.** [Card creation](../../../../crates/urbudget-core/src/accounts.rs#L353) always creates the payment category. [Posting dependencies](../../../../crates/urbudget-core/src/ordered_edits/actions.rs#L450) include accounts and categories named by the splits. [Replay](../../../../crates/urbudget-core/src/ordered_edits/actions.rs#L1151) restores the card but its payment category was never a purchase split. [Validation](../../../../crates/urbudget-core/src/domain.rs#L297) requires exactly one link.

**Fix direction.** Make the existing restore-on-reference rule include the linked payment category, reusing a valid current link and preserving any newer details. Treat the card and link as one dependency. Verify that both orders preserve the purchase and let the next upload through.

### 4. The mobile service contract is changing during the review

The inspected [Rust reply](../../../../crates/urbudget-services/src/runtime.rs#L1562) returns the payload under `ok` and additional budget metadata. [Android JNI](../../../../crates/urbudget-android/src/lib.rs#L102) and [the iOS bridge](../../../../crates/urbudget-ios/src/lib.rs#L70) forward this shape. The inspected [Swift reader](../../../../ios/UrBudget/Core/NativeCore.swift#L45) and [Kotlin reader](../../../../android/app/src/main/java/app/urbudget/nativeapp/NativeServices.kt#L180) require a Boolean `ok` and read `value`. Errors also changed from text to a structured object. Initialization and pure calculations still have the older shape.

The initial iPhone run reported ten service failures. A fresh build also failed the signed-out device-list check. The iPad run failed the signed-out device-list call. Android's lifecycle test failed while refreshing status at initialization. It entered the Kotlin failure branch, then the fallback error text lookup threw because words had not loaded. The [QA executable](../../../../crates/urbudget-services/examples/sync_qa.rs#L45) calls Rust dispatch directly, which explains why its integration suite can pass while a mobile bridge fails.

**Fix direction.** Ship the service codec and both callers together. Keep initialization and calculation decoding explicit. Test the real bridge on each platform with object, Boolean, null and structured-error replies, including a successful write followed by a reload. Verify that the mobile host never reports an already committed write as failed.

## Other confirmed inconsistencies

### 5. Identical assignment commands depend on whether SQLite already has a row

A sets Dining and Coffee to $12. B explicitly sets both to zero. B started with a zero Dining row and no Coffee row. Its queue contains only one edit. After A then B, all stores show Dining $12 and Coffee $0. With an existing $100 assignment, explicitly setting $100 produced zero queued edits and allowed a competing $70 to stand.

[The workflow](../../../../crates/urbudget-core/src/workflows.rs#L462) declares a set. [The command collector](../../../../crates/urbudget-core/src/commands.rs#L789) drops it when the byte patch is empty, except for sparse transaction forms. Carry explicit funding sets through the receipt and ownership path regardless of representation. Avoid inventing history for a zero delta. This is a command-level finding. A screen that suppresses the submission before calling Rust will not exercise it.

### 6. The final assignment can be correct while its movement history is wrong

Starting at $100, A sets $130 and B sets $120 offline. A then B produces the correct $120. The saved changes are +$30 and +$20, instead of +$30 and −$10. The current history would imply $150 from that starting point. The [history reader](../../../../crates/urbudget-core/src/search/moves.rs#L82) computes a residual for differences.

[Movement creation](../../../../crates/urbudget-core/src/workflows.rs#L45) captures the local delta. [Replay](../../../../crates/urbudget-core/src/ordered_edits/actions.rs#L1228) applies that history separately from the absolute set. Keep the authored amount, ID, time and approval. Derive the applied delta from the same Rust execution that updates the assignment. Keep original intent separately if needed for the audit trail.

### 7. A category replacement trace omits a known previous writer

The prior assignment was acknowledged and its writer ID was visible. Replacing Dining with Food consumed that assignment, moved $85 correctly and recorded five targets but zero previous writers. The tool did correctly flag a separate replacement that edited a transaction.

[The operation's declared paths](../../../../crates/urbudget-core/src/ordered_edits/actions/owners.rs#L101) contain only the source category. [Trace collection](../../../../crates/urbudget-core/src/ordered_edits/actions.rs#L882) looks up the declared paths, while [execution](../../../../crates/urbudget-core/src/ordered_edits/actions.rs#L984) discovers a wider set. Record the prior owners for the actual effects before updating the writer map. Continue redacting paths and values from the diagnostic command. This case demonstrates missing diagnostic evidence, with no observed incorrect allocation.

## How the six phases held up

| Phase | Assessment |
| --- | --- |
| Typed edits | Explicit moves and sparse transaction fields worked in controls. Equal-value funding sets still depend on the patch. Compound postings lack some required facts. |
| Shared execution | [Publish](../../../../crates/urbudget-services/src/cloud/v2.rs#L2223) and [receive](../../../../crates/urbudget-services/src/cloud/v2/read.rs#L62) share page execution. Valid local commands can still combine into an invalid page. |
| Guarded history | The completed-upload partial Undo control passed. A queued inverse can outlive the state used to calculate it. |
| Durable recovery | The frozen request and following edit survived the injected disconnect. Delivery succeeded with incorrect results when a competing writer was involved. |
| Diagnostics | The redaction regression passed. A replacement lost previous-writer evidence. |
| Independent testing | The [reference model](../../../../crates/urbudget-core/tests/atomic_operations.rs#L754) covers memos, payees, assignment sets and moves. Extend it to model prepare, competing commits, rejected and unknown receipts, Undo, Redo, dependencies and restarts. Check exact totals, history, ownership and subsequent publication in addition to equality. |

## Reproduction and interpretation

The [19 cases](cases.mjs) use three separate native Rust processes and SQLite stores with an isolated local Worker. They control delivery order explicitly. The separate live suite exercises actual WebSocket wakeups. The matrix included action pages and snapshots, each with notifications on and off. In each mode the same seven controls passed and twelve expectations failed. The 76 runs comprised 17 scenarios followed by two more in each mode. A repeat of all 19 together on the latest available live QA binary produced the same results. One simultaneous Worker startup encountered a locked disposable test database and was rerun successfully in isolation.

| Cases | Interpretation |
| --- | --- |
| `freeze-move`, `freeze-move-same`, `freeze-memo` | Stale inverse after interruption |
| `boundary-false`, `boundary-true`, `card-false` | Invalid combined state blocks publication |
| `equal-set`, `equal-zero`, `set-history`, `trace-parent` | Explicit writes, movement reporting and trace gaps |
| `freeze-replace`, `redo-move` | Two deliberately stronger expectations. Both operations were skipped with a later-writer reason. The conservative guard protects a competing edit. These are product tradeoffs excluded from the confirmed bug count. |
| `retired`, `card-true`, `noop-control`, `trace`, `relative-control`, `undo-control`, `retry-control` | Controls passed. Restoring a category definition for an independent offline purchase without restoring its old funding is intentional. |

Run from the repository root using Node 24, installed web dependencies and the Rust toolchain. The review suite exits nonzero on unmet expectations. Run each mode separately. The `502` in the frozen-request cases is an intentional local fault. Use `--only freeze-move,retry-control` for the smallest contrasting pair.

```sh
cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa
node docs/plans/2026-12-21-sync-architecture-audit/recheck/run.mjs
node docs/plans/2026-12-21-sync-architecture-audit/recheck/run.mjs --live-off
node docs/plans/2026-12-21-sync-architecture-audit/recheck/run.mjs --snapshot-live
node docs/plans/2026-12-21-sync-architecture-audit/recheck/run.mjs --compat
```

### Isolate Undo in SQLite

Run `sh docs/plans/2026-12-21-sync-architecture-audit/recheck/standalone.sh` from the repository root. It builds a separate test crate under the Cargo target directory, using the [existing fixture](../../../../crates/urbudget-core/tests/atomic_operations.rs) and [two new tests](undo.rs). The test freezes a real local move, queues Undo, closes and reopens the file, resolves the original request as rejected, then receives a peer edit and acknowledges the new page. The test uses no network or app UI. On macOS and Linux ARM64 the unrelated peer memo control passed. With a competing move both Rust runs returned $100 and $0 instead of $80 and $20.

## Platform checks and release gates

| Check | Observed result |
| --- | --- |
| Core sync regressions on macOS | 90 passed across four suites. One timing benchmark ignored. |
| Linux ARM64 | 1,412 core library and sync tests passed in an offline container. Three timing tests ignored. |
| Rust services and transport | 362 service and two transport tests passed with loopback allowed. The initial sandbox run denied test-server sockets. |
| Worker, sockets and desktop UI | 469 Worker tests, 15 live WebSocket checks, 64 focused desktop UI tests and the local diagnostic privacy test passed. |
| macOS Tauri | Four library tests passed and the edit/Undo test failed during setup. All five passed with the services test feature explicitly enabled. |
| iPhone and iPad | Each simulator reported five passes and the same failure in six targeted checks. The iPhone's earlier 30-test selection reported ten failures. Xcode stalled finalizing that first run's logs, so I repeated the smaller suite with diagnostics disabled. |
| Android | Both debug architectures built. Gradle reused 877 passing unit-test results. The isolated emulator's real lifecycle check failed during initialization. |
| x86-64 Windows and Linux | The core and test targets passed cross-target type checks. No Windows executable or Linux desktop shell ran. |

The [Tauri test](../../../../desktop/src-tauri/src/lib.rs#L344) seeds the store through `save_budget`, now [limited to tests or test support](../../../../crates/urbudget-services/src/runtime.rs#L1828). The [test dependencies](../../../../desktop/src-tauri/Cargo.toml#L30) enable core test support but omit services test support. The standard test reported `Unknown native service command: save_budget`. This is a test setup failure. Enable the feature only for tests or use the supported create/open workflow. The confirming command was `cargo test --offline --locked --manifest-path desktop/src-tauri/Cargo.toml --lib --features urbudget-services/test-support`.

**Before release**, run the fixed cases on a pinned revision. Require a successful native write, receipt, remote refresh, Undo and subsequent independent purchase across the actual hosts. Run native Windows and Linux CI plus physical Android and Apple background and reconnect tests. Check a mixed-version staging upgrade with pending saves before publishing format 5 edits. No hosted staging or physical-device run was performed here. Keep the server's ordering and notifications automatic. The Rust executor should produce the applied values, owners, inverses and movement records together at the accepted position.
