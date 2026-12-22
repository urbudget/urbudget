# Financial simplification and verification

20 December 2026 · Local working tree · Follow-up to the [implementation plan](2026-12-19-financial-simplification.md) and the two simplification reviews

## What changed

| Problem reproduced | Decision and behavior | Regression coverage |
| --- | --- | --- |
| Clearing a transaction or refreshing YNAB could leave an earlier statement attached to the wrong balance. A future cleared entry could change today's displayed amount. | Route sensitive status changes through the ordinary edit path. Refresh an existing budget through checked save. Keep first import separate. The confirmation includes its cutoff, amount and posting evidence. | [SQLite and native clearing cases](../../crates/urbudget-services/tests/clearing_consistency.rs) and [YNAB refresh](../../crates/urbudget-services/src/ynab_refresh_tests.rs) compare the persisted result, reopen the budget and check unrelated merges. |
| A pre-existing statement could contradict saved entries. | Report the affected account, date and balances. Reopening a stale confirmation requires approval and a verified backup. Leave valid older confirmations intact. | The recovery test covers rejection, backup failure, the backup contents and two subsequent reopens. A legacy record without a posting digest can only be checked against the evidence that exists. |
| The assistant could change debit signs, reactivate a reimbursement, miss a linked schedule or store an ineffective payee rule. | Map money through the bank parser. Reuse the ordinary transaction, account and payee operations when constructing proposals. | [Assistant parity tests](../../crates/urbudget-services/src/assistant/proposal_parity.rs) check mapped debits, ambiguous input, closing accounts, rule behavior and reimbursement edits. |
| A combined shortfall could require choosing an entire budget, losing an independent income correction. | Keep independent postings. Ask for each new shortfall and for any affected reconciliation separately. Where two assignment plans compete, limit the choice to the months involved and keep later independent changes. Distinguish one transfer from two. | [Financial review](../../crates/urbudget-core/src/sync_merge/financial_review.rs), [merge regressions](../../crates/urbudget-core/tests/simplification.rs) and [device histories](../../crates/urbudget-core/tests/review/histories.rs) cover both arrival orders, multiple deficits and convergence. Generic answers cannot approve a financial consequence. |
| An interruption could separate the downloaded budget from its sync base. | Legacy download uses the transactional save of the budget and its base. Newer sync checks the answer against the saved choices and values. | [Store](../../crates/urbudget-core/src/store.rs) tests abort a write and check retry and reopen. [Protocol 2](../../crates/urbudget-services/src/cloud/v2.rs) tests changed or stale choices. |
| The clients showed a different reduction from what the engine would apply for snoozed targets. | The shared summary returns the exact removable amount. Snoozing can stop a funding request while still protecting money for the goal. One base-target operation maintains goal units, metadata and future changes. | [144 generated comparisons](../../crates/urbudget-core/tests/surplus.rs) check preview and application. The independent desktop comparison went from 34 discrepancies to zero. All three clients read the [shared fixture](../../shared/fixtures/target-surplus.json). |
| Loan dates, second installment matches, spending and payday estimates disagreed across screens. | Use the contractual day across short months, validate the same payment for preview and save, and share the remaining payment calculation. Exclude investment transfers from widget spending. Respect schedules, typed paydays and income already received. | [Loan and widget cases](../../crates/urbudget-core/tests/simplification.rs) cover February, duplicate matches, extra payments, investments, typed zero and changing expected income. |
| Desktop reconciliation or card payment could depend on stale state. | Calculate reconciliation in the serialized edit queue. Use a revision-bound card preview for eligible accounts, amount owed and money set aside. Block payment while its preview is unavailable. | [App](../../desktop/src/App.test.tsx), [card payment](../../desktop/src/CardPayment.test.tsx) and [sync dialog](../../desktop/src/SyncConflicts.test.tsx) tests cover the client boundaries. |

## What stays separate

The engine prepares the financial effects of a local edit before the store builds the patch, inverse and response. Drafts, undo and redo retain their own history rules. Restore and sync adoption keep their identity, compatibility, backup and ancestry checks. A transfer identity decision has different consequences from choosing a device's value, so the merge validates a specific answer for the displayed candidate.

SQLite, offline editing, draft recovery, recorded loan payments, old file support and both sync protocols remain in place. This work did not rewrite existing budgets or reconstruct historical decisions from current balances. A change to one of those contracts needs migration and replay evidence first.

## Verification

| Run | Passed | Skipped |
| --- | ---: | ---: |
| Rust workspace | 1,854 | 5 timing tests run separately |
| Rust timing tests | 5 | 0 |
| Desktop backend, including all three optional benchmarks | 15 | 0 |
| Desktop UI | 1,841 | 1 |
| iOS simulator | 728 | 3 |
| Android debug unit tests | 942 | 1 |

The desktop production build passed. The final runs recorded 5,385 passes and zero failures, including the five Rust timing tests rerun explicitly. Five optional client benchmarks were skipped. The desktop rerun included Planner tests updated to exercise the renamed controls, forecast options and navigation.

Android also assembled the ARM64 debug app with the Rust library. iOS ran on the iPhone 18 Pro simulator. The optional client workloads are register typing and search performance checks. The [financial integrity workflow](../../.github/workflows/financial-integrity.yml) now picks up changes to shared fixtures and client sources.

### Checking the benchmark baseline

The optional desktop test initially flagged six changed month and history snapshots. Replaying the synthetic inputs with the original engine at `cc4fefdf` reproduced the old expected values. The earlier change to how much of a payment actually settles card debt accounts for the reserve and Ready to Assign differences. A through-day balance had also been added since that baseline. On the same day, removing only the new `removableSurplus` field reproduced every byte of all six pre-implementation summaries. All six report outputs were unchanged.

The [benchmark](../../desktop/src-tauri/tests/performance.rs) now fixes its calculation day and checks cleared cash, total cash, account balances and cash flow independently of the expected snapshots. All three synthetic performance tests passed. One local release-mode run with 50,000 transactions, 82 categories and 4,920 assignments measured median times of 18.94 ms for a selected month, 22.37 ms for history and 238.25 ms for the limited Quick Assign preview. These are engine measurements from one machine.

### Repeat the main checks

Run from the repository root with the appropriate toolchains installed. Select an available simulator for the last command.

```sh
cargo test --manifest-path crates/Cargo.toml --locked --workspace --no-fail-fast
cargo test --manifest-path crates/Cargo.toml --locked --workspace -- --ignored --test-threads=1
cargo test --manifest-path crates/Cargo.toml --locked --release -p urbudget-core --test funding_performance -- --ignored --nocapture
cargo test --manifest-path desktop/src-tauri/Cargo.toml --locked -- --include-ignored --test-threads=1
(cd desktop && npm run build && npm run test:ui -- --maxWorkers 3)
(cd android && bash gradlew :app:testDebugUnitTest :app:assembleDebug -PandroidAbis=arm64-v8a -PrustDebug=true)
xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination "id=$SIMULATOR_ID" CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- test
```

These suites used synthetic budgets, temporary SQLite stores, local test services and fixtures. They did not touch a live bank, YNAB account, production sync service or live assistant. Android device instrumentation, device-to-device production sync and signed release testing remain separate release checks. Planner changes were being made concurrently, so the evidence covers local working-tree runs. Rerun CI on the exact revision chosen for a signed release.
