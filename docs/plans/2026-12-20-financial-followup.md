# Financial review follow-up

These changes build on the [first verification pass](2026-12-20-financial-simplification-results.md). They preserve both sync protocols, offline editing, recovery copies, undo and imported records. No database migration is required.

## Five simplifications

1. **Both sync protocols use the same reviewed answers.** The [shared validator](../../crates/urbudget-services/src/cloud/review.rs) checks the displayed revision, identity, conflicts and permitted options. Legacy sync also checks the actual downloaded revision and the saved SQLite snapshot. A whole-budget answer can only resolve the validation question that requested it. When a partial resolution raises another question, the next review includes the earlier questions needed to reproduce it. A stale review requires a fresh sync.
2. **Local edits share one commit path.** [The store](../../crates/urbudget-core/src/store.rs) checks for pending statement repairs when loading a revision. A status change takes the full path if the selected account has a statement or any account needs repair. Both paths review the forward patch before changing the draft, keep an inverse, and use the same commit and recovery handling.
3. **The engine owns payment decisions.** A card quote binds the month, source, account details, debt and available payment money. The form sends the selection and request ID separately. The engine checks a new request against a fresh quote. It recognizes an already recorded request even after the payment changed the balance. Deliberate custom overpayments remain available. Legacy requests without a preset or a quote still work as explicit transfers. Loan quotes validate the same source, category and split references used to record the payment.
4. **Clients use shared financial results.** Forecast and widgets subtract entered and scheduled receipts from each month's estimate. Entered future receipts are also candidates for the next payday. The month overview consumes engine totals for visible categories. Target editors use the engine's accepted versions. A changed goal's companion amount uses milliunits, while unrelated imported metadata and original timestamps survive. Compatibility readers still handle older summaries and unsaved drafts.
5. **The review cases run in the regular suites.** The [17 engine regressions](../../crates/urbudget-core/tests/financial_followup.rs) run with the workspace. They include both arrival orders, a third offline device, approvals separated by a month, changed payment facts, a different account, and a SQLite reopen. They also cover 1,512 reduction cases and 576 loan preview/save combinations. The service tests cover a newer local save and a newer cloud upload. Each client tests its payment and target contracts.

## Accounting checks

- Even when two devices can each afford their own plan, the combination can run short between paydays. Sync now evaluates the current month and every distinct new limited approval month. The regression checks a combined $300 available in January, a $200 deficit in February and $800 available in March.
- Reopening a changed January 10 statement for $900 preserves the selected January 12 statement for $850 if its postings still match. The comparison displays dates and money. A separate message covers a changed set of entries with the same ending balance.
- All six selected-month and history snapshots matched the previous expected values after removing only the new `monthFunding` field from their serialized output. All six report snapshots matched unchanged. The [desktop benchmark](../../desktop/src-tauri/tests/performance.rs) checks totals against the underlying rows as well as the full output snapshots.

## Verification

| Suite | Passed |
| --- | ---: |
| Rust workspace | 1,872 |
| Rust timing cases | 5 |
| Desktop backend, including the three benchmarks | 15 |
| Desktop UI, including register typing | 1,857 |
| Android, including the opt-in register test | 945 |
| iOS simulator, including the opt-in search tests | 733 |
| **Total** | **5,427** |

The totals count each check once. The initial runs skipped five Rust timing cases and five client benchmarks. All ten passed on rerun. The shared search workload used 50,611 synthetic transactions.

The Rust, desktop, Android and iOS tests used synthetic data, temporary local stores and mock servers. The desktop production build and Android ARM64 debug build passed. The iOS run used an iPhone 18 Pro simulator. These were functional checks. Timing runs used development builds and do not certify release performance.

The [regular workspace checks](../../.github/workflows/financial-integrity.yml) include the financial regressions. The [build and test commands](2026-12-20-financial-simplification-results.md#repeat-the-main-checks) also cover the native clients. For the optional client checks, generate the synthetic search workload with the core's `search_workload` example and follow the instructions in each platform's register benchmark. No production sync, real financial accounts or physical-device testing was involved.
