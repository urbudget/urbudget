# Shared reads and attention · report

Search UrBudget (Request 57) · Checkpoint 1, first step · check S04 · [Plan](../../2026-12-17-app-wide-search.md) · [Tracker](../tracker.md)

This report is written in two passes. The contract section below was published first, in its own commit, so the search engine agent can build on it. The rest is filled in when the work is done.

## Contracts published

All of it is in `crates/urbudget-core/src/attention.rs` (new module, owned by shared reads). Wire names are camelCase.

### Needs a category

`attention::needs_category(b, as_of_date) -> NeedsCategory` and the read `needsCategory` (`commands::read`, so phones reach it through `query_budget`; desktop through the Tauri command `needs_category`).

- **Params:** `{asOfDate}` (or `today`, or `context` with a day). A month-only context is refused.
- **Rule:** `ledger::needs_category(b, t, s)` on every split of every saved transaction dated on or before the as-of day. Templates (in `schedules`) are never read. Each transaction counts once.
- **Reply:**

  ```json
  {
    "asOfDate": "2026-12-17",
    "count": 1,
    "amount": 2000,
    "byAccount": {"checking": 1},
    "transactions": [
      {"transactionId": "small", "date": "2026-12-17", "accountId": "checking",
       "budgetAccountIds": ["checking"], "amount": 2000,
       "lines": [{"ordinal": 0, "lineKey": "small:0", "accountId": "checking", "amount": 2000}]}
    ]
  }
  ```

  `transactions` is newest first (stable within a day). `lineKey` is `"{transactionId}:{ordinal}"`, the same form as `spending::Line::line_key`, valid within one revision only. `accountId` on a line is the **budget-side** account whose money it spends (for money that left the budget into a tracking account, the on-budget peer). `byAccount` counts a transaction once per budget account it spends. `amount` values are positive magnitudes.

### What needs attention

`attention::attention(b, context, options, client, budget_id) -> Attention` and the read `attention` (`commands::read`; Tauri `attention`).

- **Params:** `{asOfDate | today | context, horizonDays?: 0..=366 (default 7), client?: ClientAttentionState, budgetId?: string}`.
- **Category groups** are of the as-of month (`CalculationContext::new(asOfMonth, asOfDate)`), not the viewed month. **Bill windows** run from the as-of day through `asOfDate + horizonDays` inclusive (the widgets' warning window: on 17 December with 7 days, the 24th is in and the 25th out).
- **Reply:**

  ```json
  {
    "asOfDate": "2026-12-17", "month": "2026-12", "through": "2026-12-24",
    "groups": [
      {"kind": "overspent", "availability": "complete", "count": 0, "destination": "budget.overspent", "members": []},
      {"kind": "needsCategory", "availability": "complete", "count": 1, "destination": "transactions.needsCategory",
       "members": [{"kind": "transaction", "transactionId": "small", "accountIds": ["checking"], "lineKeys": ["small:0"]}]}
    ],
    "complete": true,
    "allClear": false
  }
  ```

- **Groups never add up.** There is no total. `allClear` is true only when every group present is `complete` with `count: 0` and no client summary was rejected. A group whose source fails is `unavailable` with `count: null`, never empty.

| `kind` | Members | `count` | Destination key | Notes |
| --- | --- | --- | --- | --- |
| `overspent` | `category {categoryId, amount}` (amount overspent) | categories | `budget.overspent` | Visible, non-placeholder categories with Available below 0 in the as-of month |
| `underfunded` | `category {categoryId, amount, review?, incomplete?}` (amount needed) | categories with a need above 0 | `budget.underfunded` | `needed > 0` with Available at least 0. A linked loan goal with `effectiveTarget.review` or `incomplete` is listed with that mark and makes the group `partial` |
| `overdueBills` | `arrears {scheduleId?, loanAccountId?, categoryId?, count, earliest, latest, total, dueDates}` | schedules or loans with missed payments | `schedules.missed` | `occurrences::read` arrears, money out only, grouped by schedule (or loan). `partial` when the occurrence walk was incomplete |
| `needsCategory` | `transaction {transactionId, accountIds, lineKeys}` | transactions, each once | `transactions.needsCategory` | The `needsCategory` set above; `accountIds` are the budget-side accounts |
| `unapproved` | `transaction {transactionId, accountIds: [accountId], lineKeys: []}` | transactions | `transactions.unapproved` | `approved: false`, dated through the as-of day |
| `flagged` | `transaction {transactionId, accountIds, lineKeys}` | transactions | `transactions.flagged` | The sending side's `flag`, and each receiving leg's `transferSource.flag_color` (search plan 4.3). `lineKeys` name flagged receiving legs; none means the whole receipt |
| `loanRepairs` | `loan {loanAccountId, issue: record \| newerVersion \| timeline, repairs, reviews}` | loans | `loans.repairs` | Damaged or newer-version records, and planned loans whose timeline has repairs or reviews |
| `fundingReview` | `funding {key, dueDate, categoryId?, status: short \| unknown, shortfall?, arrears}` | bills | `bills.funding` | `funding::reserve` over the same occurrences: short beyond any optional extra, or unknown; money out only; a move between accounts only when it pays a loan. `arrears: true` marks a missed group (`key` names its earliest date). Unknown proves neither funding nor a shortfall |
| `incompleteForecast` | `forecast {reason, loanAccountId?}` | problems | `reports.forecast` | `occurrences` stop reasons, and each planned loan whose timeline can't be laid out |
| `syncReview`, `importReview`, `savedViewRepair`, `bankMessages` | none (the client keeps them) | the client's count | the client's key, or `sync.review`, `imports.review`, `savedViews.repair`, `bankMessages.pending` | Merged from `ClientAttentionState`; carry `handle` |

**Destination keys.** The names in the table are the ones the attention read emits. The engine agent registered them unchanged in search contract version 2 (`e4066515` on `worktree-agent-a8555946ba9ea83d5`): `budget.overspent`, `budget.underfunded`, `schedules.missed`, `loans.repairs`, `bills.funding`, `reports.forecast`, `sync.review`, `imports.review`, `savedViews.repair`, `bankMessages.pending` (Android only), with `transactions.needsCategory`, `transactions.unapproved` and `transactions.flagged` the register filters it already had. If the registry ever renames one, change the constant in `attention::destination` (one place) and this table.

**One type at integration.** `search::contract::ClientAttentionState` at `e4066515` reads and writes the same JSON as `attention::ClientAttentionState` (checked field by field: `profileId`, `budgetId`, `sourceRevision`, `asOf`, `groups`; each group `kind`, `availability`, optional `count` skipped when absent, `destination` defaulting to `""`, required `handle`; `deny_unknown_fields` on both levels; the same 13 kinds and 4 availabilities). The differences are names and rules: its `ClientAttentionGroup` and `AttentionKind` are this module's `ClientGroup` and `Kind`, and it has no `validate()`. The engine side should change: at integration `search::contract` re-exports this module's types (`pub use crate::attention::{Availability, ClientAttentionState, ClientGroup as ClientAttentionGroup, Kind as AttentionKind};`), as its adapter comment already plans, so the client-kinds-only, each-once, 16-group, 128-character and no-count-without-availability rules live in one `validate()` that both the attention read and `search_sources` call.

**`ClientAttentionState`** (request field `client`; `deny_unknown_fields`):

```json
{"profileId": "local", "budgetId": "b-123", "sourceRevision": "sync:42|views:1", "asOf": "2026-12-17T09:30:00Z",
 "groups": [{"kind": "bankMessages", "availability": "complete", "count": 3, "destination": "", "handle": "pending-sms"}]}
```

- Only the four client kinds, each at most once, at most 16 groups. `handle` and `destination` at most 128 characters. A count only with `complete` or `partial`.
- No raw messages, payees, amounts, conflict contents or saved predicates: the type has no field for them.
- `budgetId` in the request is the open budget's identity. A summary for another budget is left out and the reply says `clientMismatch: true` (and `allClear` is false). `unsupported` client groups are dropped. The reply echoes `clientRevision` so the client can discard a stale answer, and the client revalidates its `handle` before opening.

### Guide reads with an explicit context

- `guide::explain::explain(b, context, subject)`: explanations use the selected month (`context.viewMonth`) seen on the as-of day. `guideExplain` takes `month` and now `today` (or `asOfDate` or `context`); without a day it uses the device's local day.
- `guide::journey::checkin(b, today)`, `guide::journey::journey(b, today, ticks)` and `guide::tip(b, month, today, seen)` keep their signatures and build `CalculationContext::new(today's month or month, today)` for `engine::calculate_in`.
- `guide::journey::needs_category` is gone: the check-in, the toCategorize tip and every count use `attention::needs_category`.
