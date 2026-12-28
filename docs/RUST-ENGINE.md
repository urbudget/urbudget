# Rust budget engine

The accounting modules live in `crates/urbudget-core`. The desktop app calls them from its Tauri
host, Android through `crates/urbudget-android` (JNI) and the iPhone through `crates/urbudget-ios`.
`crates/urbudget-services` holds the shared SQLite application runtime, the cloud account and
sync, Play subscription verification, the vault, bank networking and the assistant. Run the
shared tests from the repository root with `cargo test --manifest-path crates/Cargo.toml`;
desktop's `npm test` runs them and the Tauri host's tests.

The Rust engine implements a cash-backed envelope budget with YNAB-style credit card payment
categories. Actual Budget is a useful comparison, but its credit-card and debt model is different.
Matching Actual's results is therefore not a substitute for checking YNAB behavior.

This guide describes the current implementation. Its YNAB comparison covers the documented
scenarios, not complete equivalence to every YNAB feature or imported budget. The October 2026
audit and performance history behind it is in Git (`git log -- docs/RUST-ENGINE.md`).

## Calculation path

| Module | Responsibility |
| --- | --- |
| [domain.rs](../crates/urbudget-core/src/domain.rs) | Budget records, integer money, input validation, account/category summaries and reconciliation. |
| [ledger.rs](../crates/urbudget-core/src/ledger.rs) | Borrow ordinary transactions; expand transactions containing split transfers into accounting legs; classify income, expenses, opening entries and uncategorized outflows. |
| [engine.rs](../crates/urbudget-core/src/engine.rs) | Replay monthly activity, reserve funded credit purchases, roll categories forward and derive Ready to Assign. |
| [targets.rs](../crates/urbudget-core/src/targets.rs) | Calculate target funding from assignments, available balances, recurrence dates and the reference month. |
| [schedules.rs](../crates/urbudget-core/src/schedules.rs) | Validate recurring transactions and calculate upcoming category requirements. |
| [workflows.rs](../crates/urbudget-core/src/workflows.rs) | Preview and apply allocation workflows using engine results. |
| [reimburse.rs](../crates/urbudget-core/src/reimburse.rs) | A deposit's lines name the expense (`reimburses`) and take its categories in proportion. Each line records whether the deposit was created here (`reimbursementDeposit`). Reversing deletes a dedicated deposit and only unlinks existing, shared or imported money. Older unmarked deposits require an explicit choice to delete. |
| [commands.rs](../crates/urbudget-core/src/commands.rs) | The engine's methods by name: `apply` for those that change a budget, `read` for those that don't, `apply_steps` for a list of them. The stateless engine (`invoke_json`) and the services' `edit_budget` and `query_budget` all call these, so a method can't behave differently on the two paths. |
| [repeating.rs](../crates/urbudget-core/src/repeating.rs) | `repeatingPayments`: payments in the register that come round at a steady pace and have no schedule, with the frequency, the next date and what they cost a month. The person dismisses or schedules each; nothing is added by itself. |
| [widgets.rs](../crates/urbudget-core/src/widgets.rs) | What the widgets show, and `billReminders`: what falls due in the next 30 days, a day at a time, for the phones to plan their notifications with. |
| [ynab.rs](../crates/urbudget-core/src/ynab.rs) | Import/export conversion and comparisons against source account and category-month totals. |
| [store.rs](../crates/urbudget-core/src/store.rs) | SQLite persistence, row-level commits, revision checks and cached budget drafts. Persistence is separate from envelope arithmetic. |

`calculate` produces a selected month's summary. `calculate_history` produces the monthly
history through that month. Both validate the budget, expand the ledger, index accounts and
categories, and replay from the earliest relevant transaction or assignment month. Assignments
are grouped by month, and target assignment totals use a cumulative index instead of repeatedly
scanning the complete assignment list.

The selected-month path builds only its final summary. Refill targets retain compact prior
availability; full history evaluates schedules through one recurrence index. Credit funding
matrices contain only credit accounts, monthly buffers are reused, and sorting reads each
transaction's creation timestamp once. Reports sweep one chronological expanded ledger.
Derived native reads clone one immutable draft snapshot and release the persistence lock before
calculating. Obsolete queued UI reads are skipped without reordering writes or saves.

Money uses signed integer cents. The YNAB importer converts milliunits only when the amount is
exactly representable in cents; it rejects sub-cent values instead of rounding them. Validation
checks dates, IDs, references, split totals, record limits and the supported numeric range.

Account summaries deliberately report working and cleared balances across the whole recorded
ledger. Monthly category calculations use balances through the selected month. An account
balance shown beside a past budget month is therefore not that month's closing balance.

Within each month, cash activity gets funding priority. Remaining category funds reserve cash
for credit purchases in transaction order, after accounting for refunds. Credit purchases
reduce the spending envelope; the funded portion increases the related payment envelope.
Tracking-account transfers use the account on the budget side to determine whether the movement
is cash or credit, regardless of which side stores the transaction.

The main accounting relationships are:

```text
category available = positive carry from last month + assigned + activity
budget cash = cash-account balances + positive on-budget credit balances
raw Ready to Assign = budget cash - total category available - credit overspending
next month's category carry = max(category available, 0)
```

Keeping current cash overspending negative until rollover postpones its Ready to Assign impact
until the next month. Subtracting current credit overspending separately prevents unfunded
credit purchases from creating spendable cash. Credit payment categories can themselves become
negative when payments exceed their reserve.

For every month, past ones included, `calculate_at` also reserves amounts assigned in later
months, as YNAB's budget screen does: it shows `max(0, ready - future)` when the later months'
total is positive and `ready` is not negative, and `ready` otherwise. It exposes both the
displayed Ready to Assign and `future_ready_to_assign`, which can reveal a future shortfall even
when the displayed current amount is zero. `calculate_history` returns the underlying monthly
figures before this selected-month presentation adjustment; those are what YNAB's API reports
as `to_be_budgeted`, so the import audit compares them.

`future_shortfalls` separately checks the cumulative assignments at every future month. A
later negative assignment cannot hide an earlier shortage. Global auto-assignment reserves the
largest future cumulative obligation; future transactions are not treated as money held now.
Shortfalls are only reported from the calculation month on: before it, money that came in later
funds the later months. A past month's assignment is limited to the Ready to Assign it shows.

One reference month now controls both future assignments and refill targets. An explicit
`calculate_at(..., as_of)` takes precedence; otherwise the engine uses `calculationAsOfMonth`
metadata when present, or the local current month. `needed_indexed_at` receives that same
reference month. This makes tests and historical simulations independent of the wall clock.
The UI shares a reference-month clock and refreshes on month boundaries, focus and visibility.
Summaries and previews are keyed by budget identity, selected month and reference month. Pending
same-month rows are inert; failed or changed-month results cannot supply financial actions.
Quick Assign confirmation displays a native calculated result, including future shortages.
Applying it checks and temporarily freezes its reference month, then restores the original
metadata. Queuing a confirmation across rollover requires a refreshed preview.

## Automatic sync and financial calculations

Rust owns budgeting decisions and the ledger. The Worker orders encrypted
saves for one budget incarnation, checks the expected parent, issues a receipt
for each save and notifies peers. A missed notification delays catch-up. It
does not change the accepted order. Startup, reconnect and resume use the same
reader. Sync never asks the user which plan, transaction or version to keep.

### Applying edit replies

The [Rust edit service](../crates/urbudget-services/src/edit_history.rs) sends an
`editResult` with version 1. A `patch` or `unchanged` result names the
`baseToken` the host must still hold. A `snapshot` supplies a replacement
budget. Each host decodes the result before adopting its revision token.
On an unsupported result or a stale base, refresh from SQLite without sending the
edit again. A replayed request can return current state after another save.

[Funding history](../crates/urbudget-core/src/funding.rs) borrows one immutable
budget and keeps its calculation context and occurrences together. Summaries
and reservations share this context. The caller supplies the date or month.
Reusing a summary for a local edit requires the matching revision and period
and an edit that preserves the calculation inputs.

### Ordered edits and Undo

[Commands](../crates/urbudget-core/src/commands.rs) record ordered operations.
An absolute assignment writes the chosen amount, including an explicit zero.
A move records a source, a destination and an amount. If a competing save is
accepted first, the sender executes pending operations on that parent. Two
separate purchases both count, and an overassigned plan stays overassigned.
The most recently accepted valid write to a scalar wins. An incompatible
posting route can be superseded without discarding an independent memo.
Movement history uses the actual change at that position. Assigning 130
and then 120 from an initial 100 produces movements of +30 and −10.

[Execution](../crates/urbudget-core/src/ordered_edits/actions.rs) also
captures local reversal evidence. Before an upload the sender checks that the
[mechanical reader](../crates/urbudget-core/src/ordered_edits/effects.rs)
reproduces its rows and writers. The promoted stream contains the resulting
writes or a checkpoint. Its reader never runs Quick Assign, import matching,
schedule selection or another feature decision on the accepted save.
Compatibility readers remain available for older ciphertext.

[Publication](../crates/urbudget-core/src/ordered_edits.rs) keeps the candidate,
optional effect page and private execution record together until the request
is stored. A different parent or journal invalidates the preparation even
if replay would produce the same visible budget. The old merger and its
review types compile only for historical tests.

Desktop, iOS and Android use the [same example replies](../shared/fixtures/edit-results.json)
to test decoding and application. A patch requires an object and the
expected predecessor token. An unchanged result also requires an empty
patch and the same token. A snapshot replaces the entire view and carries
a budget object with no predecessor. Its optional patch can only be an
empty object. A malformed tagged reply requires an automatic reload.

A retry uses immutable upload bytes. A pending Undo waits behind an uncertain
request. A proven unpublished tail can be withdrawn, including an isolated
rejected pair after receipt lookup. For an accepted save, Undo and Redo use
the actual private before-values and check ownership on the whole parent.
An intervening writer can protect an entire connected movement while a memo
remains independently reversible. An identical write by another device also
counts. Ordinary editing protections such as confirmation for changing a
reconciled entry belong to the authoring UI.

The [SQLite tests](../crates/urbudget-core/tests/atomic_operations.rs) exercise
receipt transitions, interruption, independent arithmetic and ownership.
The [multi-device tests](../web/scripts/sync-v2-execution.mjs) exercise real
Rust clients with a disposable Worker. See the [protocol and release
controls](../web/SYNC_V2.md#what-each-encrypted-update-contains).

### Adding an edit to the shared engine

1. Describe the selected fields in [CommandWrites](../crates/urbudget-core/src/commands.rs)
   and handle the variant in the [writer](../crates/urbudget-core/src/ordered_edits/actions/writer.rs).
   Preserve explicit equal values, removal, and empty collections. A missing
   field should convey no instruction. A value comparison alone cannot express
   which rows a user selected.
2. Put the prerequisites for one indivisible decision in the
   [operation](../crates/urbudget-core/src/ordered_edits/actions/decisions.rs).
   A transfer route must be valid as a whole. Its memo is independent. Bind
   an option to its feed and account, and a clearing to its posting leg.
   Evaluate the decision on the accepted parent before mutating anything.
3. Give shared relationships a stable [ownership path](../crates/urbudget-core/src/ordered_edits/actions/owners.rs).
   Moving a feed between two accounts changes the same assignment. A later
   reassignment must block an old Undo even if it touches a different account.
   Use the [recording scope](../crates/urbudget-core/src/ordered_edits/actions/recording.rs)
   to capture the before-values, inverse and forward effects together. Keep
   full recording for any operation whose entire footprint is unknown. A
   scalar optimization must account for every guard and side effect.
4. Keep feature decisions out of hosts, WebSocket handlers and effect readers.
   A reader must be able to apply the recorded values and owners mechanically.
   If pending work needs different replay semantics, version the private codec
   and test it alongside old queued edits.
5. Add a [multi-device test](../web/scripts/sync-v2-decisions.mjs) covering
   both arrival orders, an equal decision, a changed prerequisite and an
   independent field. Assert the expected values, relevant ownership and
   Undo behavior as well as convergence and empty queues. Include a case
   with a receipt boundary and one with the predecessor still pending.

## YNAB and Actual Budget comparison

The following comparisons use official documentation reviewed on 2026-10-20. Actual's envelope
mode is the comparison unless stated otherwise.

| Area | YNAB | Actual Budget | Engine approach |
| --- | --- | --- | --- |
| Positive category carry | Unspent Available carries forward. | Positive category balances carry forward. | Preserves positive carry. |
| Negative category carry | Cash overspending reduces next month's Ready to Assign; credit overspending becomes a payment shortfall. Negative category Available resets. | Overspending normally reduces next month's To Budget, but a category can explicitly roll negative balances forward. | Uses the YNAB distinction; no per-category negative-rollover mode. |
| Credit purchases | Funded purchases move cash into a payment category. | Credit accounts do not require special payment categories; their negative balances already reduce on-budget funds. | Uses paired payment categories and separately tracks unfunded credit spending. |
| Existing card debt | Assign directly to the payment category to fund repayment. | A negative debt category with rollover can represent carried debt. | Keeps account debt separate from payment cash. |
| Future planning | Assign existing money into future months; future refill targets do not count still-spendable carry. | Supports holding income for the next month. A separate tracking-budget mode permits forecasting income. | Uses existing cash and future assignments, not forecast income. |

The rollover rules come from [YNAB's monthly rollover guide](https://support.ynab.com/en_us/when-the-month-rolls-over-a-guide-rkyyd6qC9)
and [Actual's budgeting guide](https://actualbudget.org/docs/budgeting/). The different card models
are described in [YNAB's credit-card guide](https://support.ynab.com/en_us/handling-credit-cards-overview-ry7cNub1s),
[Actual's credit-card overview](https://actualbudget.org/docs/budgeting/credit-cards/) and
[Actual's debt workflow](https://actualbudget.org/docs/budgeting/credit-cards/carrying-debt/).
See [Actual's tracking-budget documentation](https://actualbudget.org/docs/getting-started/tracking-budget/)
for its separate forecasting mode.

Additional YNAB rules guide the edge cases:

- Cash spending has priority when cash and credit share an underfunded category.
  [Overspending guide](https://support.ynab.com/overspending-in-ynab-a-guide-ryWoxEyi).
- A positive credit balance acts as cash. Spending that positive portion must not also reserve
  another card payment. Transferring a returned credit balance to checking does not add it to
  the budget a second time.
  [Positive card balances](https://support.ynab.com/en_us/credit-cards-with-a-positive-balance-an-overview-By_H6uzJo).
- A debt balance transfer between credit cards does not automatically move either payment
  category. A cash advance to a cash account raises Ready to Assign without funding repayment.
  [Balance transfers](https://support.ynab.com/en_us/how-to-make-a-credit-card-balance-transfer-ry5ETLWJo),
  [cash advances](https://support.ynab.com/en_us/credit-card-cash-advances-an-overview-Hy6PmlOC9).
- A categorized refund restores its spending category and can reduce the payment category below
  zero. A statement credit categorized to Ready to Assign reduces debt without automatically
  releasing payment reserves. Excess reserves can be moved manually.
  [Refunds](https://support.ynab.com/en_us/credit-card-refunds-and-returns-H1J7qDWkj),
  [statement credits](https://support.ynab.com/en_us/credit-card-rewards-and-statement-credits-a-guide-ryoRzYY0q).
- Refill targets ignore prior-month carry while viewing a future month. Set-aside targets ask
  for fresh funding, and weekly requirements depend on the chosen weekday's occurrences.
  [Target types](https://support.ynab.com/en_us/getting-started-with-targets-ryAEP08xC).
- Underfunded auto-assignment also considers payment categories with an unfunded debt balance
  and no target. These are funded after spending priorities; a configured payment target can
  instead express a debt-repayment plan.
  [Underfunded logic](https://support.ynab.com/en_us/underfunded-a-guide-BJwPhQO09).

## Funding, Age of Money and limits

Funding priority follows [YNAB's Underfunded guide](https://support.ynab.com/en_us/underfunded-a-guide-BJwPhQO09):
an overspent category's requirement, then dated obligations and weekly checkpoints, monthly
end-of-month targets, future targets, and card payment obligations. A payment category without a
target asks for the selected month's uncovered debt. An undated balance goal stays available for
funding a selected category. A scheduled category's remaining monthly amount is funded as one
obligation, ordered by its earliest due date (a local choice, not yet compared with YNAB).

Age of Money nets the cash legs of each saved transaction before FIFO aging: a split's expense
parts and refunds are one outflow, transfers between budget cash accounts net to zero, and card
payments consume cash. The last ten outflows' weighted ages are summed, divided by ten (also before
there are ten) and rounded to the nearest day. Opening cash uses the first recorded date, so the
figure is an estimate for imported and opening balances.
[YNAB Age of Money](https://support.ynab.com/en_us/age-of-money-H1ZS84W1s).

Inputs are checked before arithmetic: four-digit dates, account and category references, CSV
amounts, target metadata (unknown optional target fields are kept), and loan payoff searches,
which verify a feasible bound and the final projection. Snoozes take RFC3339 timestamps, as in
the [YNAB API model](https://github.com/ynab/ynab-sdk-python/blob/main/docs/CategoryBase.md),
and older month or date values.

Money is integer cents, at most 1,000,000,000,000 per item; recorded money plus target exposure,
summary columns and scheduled monthly requirements must stay within 9,000,000,000,000,000
(`domain.rs`). Other limits: 500,000 expanded ledger entries, 1,000,000 recorded splits, 2,000
schedules, 10,000 occurrences per schedule and 1,000,000 per calculation. These are implementation
limits, not YNAB rules; work past them is refused, never silently truncated.

## Performance

The engine replays accounting history, so an edit's totals grow with the ledger. Incremental
month caching and release-profile benchmarks are separate future work
([follow-up](FOLLOW-UPS.md#what-fast-edits-on-android-left)). Persistence is already incremental:
the store writes only the rows an edit changed (`Store::edit` and `edit_steps`), and every app's
edits, Undo and Redo take that path (`edit_budget`, `undo_budget` and `redo_budget`, with one
history in `crates/urbudget-services/src/edit_history.rs`).

A budget is checked in full once per edit, on the result. `domain::known_valid` marks a borrowed
budget that has just been checked, so the reads that follow (totals, funding, history) don't check
it again; debug builds still do, and fail if the mark is wrong. An edit's reply carries a list that
only grows (`moneyMoves`) as `patch.extras.append`, with how many rows to keep and the rows to add,
in place of the whole list. `shared/fixtures/patch-cases.json` holds the cases all three apps test
their patching against.

Three ignored synthetic benchmarks print timings when run explicitly, from the repository root:

```sh
cargo test --manifest-path crates/Cargo.toml -p urbudget-core --lib ledger::tests::benchmark_split_expansion -- --ignored --nocapture
cargo test --manifest-path crates/Cargo.toml -p urbudget-android --release --test edit_cost -- --ignored --nocapture
cargo test --manifest-path desktop/src-tauri/Cargo.toml --test performance -- --ignored --nocapture
```

## Not yet verified against YNAB

`ynab::audit` compares a source export's account balances and monthly assigned, activity and
available values; rechecking a known export after a change is stronger evidence than synthetic
tests alone. These areas still need captured source examples before their rules change:

- Date-only imported transactions do not establish intraday order. Exact allocation across
  multiple cards, refunds crossing zero or arriving on an already-positive card, and transfers
  from a positive card into another card require captured source fixtures. The documented
  general cash/debt rules do not fully specify those combinations.
- Newer YNAB behavior includes a special Credit Card Interest system category that does not
  automatically reserve payment money. The engine does not yet model an explicit equivalent
  role. Ordinary expense names must not be used to guess that role.
  [YNAB credit-card behavior](https://support.ynab.com/en_us/handling-credit-cards-overview-ry7cNub1s).
- Credit-card payoff-by-date targets depend on changing debt and payment availability. The
  generic dated-balance target implementation is not an exhaustive match for that feature.
  [Paired-account targets](https://support.ynab.com/en_us/paired-targets-BJJI8rdC5).
- First-plan-month target handling needs the plan's creation day, which this model does not
  retain. The exact priority between multiple scheduled dates in one category also needs a
  source fixture; the local implementation uses the earliest remaining due date.
- New-loan first-month interest and other lender-specific interest conventions need explicit
  account-creation/source fixtures. Current loan calculations retain the documented local
  monthly interest model; they are not a statement-by-statement lender simulator.
- Twice-a-month anchors on the 31st, Reduce Overfunding after negative assignments, and
  historical selected-month Ready to Assign across a reference-month rollover still need
  captured YNAB examples before changing their semantics.

Keep private exports and detailed local evidence outside committed documentation, following
[artifact retention](ARTIFACTS.md). Checked-in fixtures should be synthetic or deliberately
sanitized, with the expected YNAB behavior and its source stated.
