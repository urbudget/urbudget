# Persisted loan records

This contract supplements [sections 9.4–9.6](2026-12-17-urbudget-implementation-plan.md#s9-4). Owners 01 and 05 implement and test the reader, merge and posting logic before enabling adoption. It defines proposed fields. No existing file needs to change on open. Use budget schema 3 / SQLite storage protocol 4 for confirmed new loan records. Ordinary legacy loans retain their calendar-month representation.

## Encoding and identity

Use camelCase wire keys in flattened extras. Money is a checked integer in hundredths of the budget currency. Allocation and cost values are positive magnitudes. The enclosing ledger keeps its signed values. For a required-mode plan, atomically update the commitment only with confirmed new terms. Include `monthlyEscrow` in that same agreement and retain it with prior component history. A date is a validated local `YYYY-MM-DD` string. IDs are nonempty strings within the existing [100-byte bound](../../../crates/urbudget-core/src/domain.rs#L157). Omit unused optionals. Treat an omitted list as empty. Write `version: 1` on each new structured root defined below except the existing goal and a bare collection. Validate values before commit. Retain unknown extra keys. Unsupported versions of a financial record require update or recovery before writing that budget.

| Location and wire field | Stored shape and invariant | Merge unit | Fresh Start |
| --- | --- | --- | --- |
| `Split.extra.legId` | String, `lg-` plus an opaque ID, unique within its saved transaction. Allocate once for a durable reference. A reference is `{transactionId, legId?}`. Omit the leg only for a whole posting. Preserve YNAB's [existing split id](../../../crates/urbudget-core/src/ynab.rs#L126) independently. | Part of the retained split. A new, duplicated or newly materialized leg receives fresh identity. Stable retries reuse it. | Preserve IDs on retained legs. Convert removed evidence to history before dropping live links. |
| `loans[].payoffPlan` | [Required fields and example](2026-12-17-urbudget-implementation-plan.md#s9-4). Optional `payoffBy` date, `sourceAccountId` string, `linkedScheduleId` string paired with `firstScheduleDate` date and `monthlyEscrow` integer between zero and `monthlyFees`. First schedule and first loan dates anchor recurrence independently. | Whole agreement including terms, rate history, category, schedule linkage and funding consent. | Carry the agreement with original anchors. A missing required reference needs repair or an explicit detach. |
| `Category.extra.goal` | `goal_type: "LOAN"`, sorted distinct nonempty `loanAccountIds: string[]`, plus optional existing snooze. Category `target` is zero. This array records consent for the exact set, even for one member. | Goal, target and corresponding loan links form one membership decision. Never union conflicting sets. Preserve a compatible snooze. | Preserve exactly the confirmed set. Revalidate referenced accounts, do not silently expand it. |
| `Transaction.extra.loanAllocations` or `Split.extra.loanAllocations` | Array of Allocation on the cash transfer, stored once on its saved owner. A split transfer uses its own leg. No projected mirror, header duplication or automatic label inference. | Transaction money unit and original date. Different real payments can satisfy one installment. | Keep retained payments. Fold dropped installment credits into history without posting cash again. Principal-only money is already capitalized. |
| `Transaction.extra.loanCharge` or `Split.extra.loanCharge` | One Charge on a standalone cost row or each separately itemized expense leg. Follow the [owner table](#ownership). Never duplicate a charge across both. | Same money unit, with component coverage checked across records. | Fold removed components into history. Keep pending cost links live. |
| `loans[].periodAdjustments` | Array of Adjustment for explicit opening credits or waivers, outside the plan. | Keyed by adjustment ID. Review incompatible totals for a period as one change. | Carry once, separate from ledger-derived history. |
| `Budget.extra.freshStartHistory.loanPeriods` | Array of Period for removed, confirmed facts. Compatible with the existing `loanInterestMonths` history. | One summary per loan account and original due date. Never add two replicas of one summary together. | Carry prior summaries and fold only newly capitalized facts. No contribution from retained or future entries. |
| `Schedule.extra.loanPauseReason` | Optional `payoff`, `closed`, `review` or `manual`. Existing paused rows without a reason behave as manual. | Group with paused state, anchor, next date and template. | Preserve reason and referenced schedule when retained. Payoff reversal may resume only its own pause after validation. |

A new stable split reference required for a loan is part of the protected loan edit. Do not backfill `legId` for ordinary unrelated legacy edits. Keep the existing `scheduleId` and `scheduledDate` on a posted occurrence. A materialized template does not inherit a prior transaction's payment ID, cost link or bank evidence.

<a id="ownership"></a>

## One owner for each payment and cost

Pick the owner from the saved transfer destination, never from the number of category splits. A transfer across the budget boundary can have [required category splits](../../../crates/urbudget-core/src/domain.rs#L286) even when the entire payment goes to one loan. Apply this validation in the shared Rust writer, after merge and when constructing an inverse.

| Saved shape | Allowed loan evidence |
| --- | --- |
| Top-level `transferAccountId` | Put `loanAllocations` on the transaction only. Its splits describe the transfer's categories. No `costLegIds`, split allocations or charge fields anywhere on this transfer. A separately posted lender charge is a distinct saved row. |
| No top-level destination, one or more transfer splits | Only each loan transfer split can carry its own `loanAllocations`. A non-transfer expense sibling can carry `loanCharge` with source `sibling`. Give every referenced split a stable `legId`. Only a transfer split may list `costLegIds`, and only for distinct expense siblings of this transaction covering the same loan and period. |
| Standalone charge without a transfer | A single charge covering the full debit uses header `loanCharge` even if the amount has category splits. If separately itemized, use charge-bearing expense splits only. No payment allocation. |

Reject a header with both roles, the same field at header and split level, a split with both roles, self-links, reused or dangling costs and any disagreement with the saved cents. Require each sibling charge to be owned once. Preserve unrelated splits. On invalid incoming evidence show recovery before writing. Never choose a winner by array order.

**Shape changes.** Convert 45000 gross to a 39000 principal leg plus a 6000 interest expense in one previewed action. Move the allocation off the header to the new transfer leg, preserve its period and gross credit, link the cost leg and explicitly reconcile any prior estimate. On collapse, clear the split tags and move the allocation to the surviving whole transfer only after confirming how to preserve the cost, for example as a distinct 6000 loan-side charge paired with a 45000 gross transfer. If removing the expense instead, re-preview the new cash, coverage and principal. Never silently discard real bank evidence. Reordering preserves IDs. Ambiguity requires a remap or cancellation. Undo and redo restore one valid shape. Test both directions and deliberately malformed duplicates under L07 and X08.

**Fresh Start.** Extend [`History`](../../../crates/urbudget-core/src/fresh_start.rs#L56) with a defaulted `loan_periods` collection serialized as `loanPeriods`, omitted when empty, and a flattened map for unknown compatible fields. Round-trip an unknown history key, existing bank IDs, legacy interest months and retained live payments through two calls to `prepare`. Do not classify the same planned charge as legacy interest as well. No backfill on a normal open.

## Record shapes

- **Allocation** contains `version`, `loanAccountId`, `kind` (`installment` or `principalOnly`), `amount` and optional `dueDate`, `scheduleId`, `scheduledDate`, `scheduledAmount` and `costLegIds: string[]`. Require `dueDate` on installment portions. Principal-only has no period or schedule credit. The three schedule fields are all-or-none. `scheduledAmount` is the portion included in that payment that consumes the named occurrence, at most `amount`. Allow `costLegIds` only on a split transfer allocation and resolve them inside this transaction. Do not link a cost twice. Combine entries for the same owner, loan, kind, due date and occurrence. Different due dates require distinct entries.
- **Charge** contains `version`, `loanAccountId`, `dueDate`, `source` (`generated`, `statement` or `sibling`), and nonnegative `interest`, `fees`, `escrow` and `unclassified`. Their sum must equal the absolute ledger debit. For an estimated charge with confirmed escrow, fees are `monthlyFees - monthlyEscrow`. When the composition is unknown use `unclassified` for the combined non-interest amount and suppress a second estimate of either component. For an ambiguous statement debit require review before estimating anything it may cover. Keep the real posting date and bank IDs.
- **Adjustment** contains `version`, stable `id` (`adj-` plus a fresh opaque identifier, allocated before preview and reused on retry), `kind` (`openingCredit` or `waiver`), `dueDate`, `component` (`installment`, `interest`, `fees`, `escrow` or `unclassified`), `amount` and optional `reason` text. The owning loan supplies its ID. An opening credit represents earlier evidence outside retained ledger coverage. It affects the open obligation only. Waivers reduce that requirement and never create cash, a transaction, interest paid or principal reduction. A reversal removes the tagged adjustment. Do not count both an opening credit and a retained or summarized payment for the same amount.
- **Period** contains `version`, `loanAccountId`, `dueDate`, `paid`, `interest`, `fees`, `escrow`, `unclassified` and `occurrences: [{scheduleId, scheduledDate, covered}]`. All amounts are nonnegative. `paid` is the gross installment credit actually capitalized, excluding extra principal and waivers. Occurrence coverage is a subset of that credit. Keep a period even if only a charge survives. Resolve derived allocations before dropping their source. Sum distinct source legs once in the creation transaction. Do not copy whole historical transactions, private text or stale leg references.

One `amount` of 45000 on a gross 45000 transfer with a separate loan-side 6000 charge credits 45000. A 39000 transfer plus a sibling expense of 6000 also credits 45000 when the transfer allocation references that expense. A standalone loan-side charge never increases the credited amount. Validate the sum over the cash owner against its magnitude plus referenced sibling costs. Keep excess principal in a separate allocation. Never count a confirmed installment twice through ordinary replay.

<a id="partials"></a>

## Partial-payment fixtures for X13

Apply coverage to the unpaid minimum first, then to the explicitly scheduled extra. Only the part of gross credit that consumes the occurrence becomes `scheduledAmount`. Never apply a principal-only choice to the schedule. The remaining scheduled cash equals the original occurrence amount less distinct confirmed coverage, bounded by remaining payoff. A separately planned extra is the unpaid part of the accepted total outside that occurrence. Use integer hundredths throughout.

### A · Minimum-only schedule

An accepted 15000 transfer on January 17 against the January 18 schedule linked to January 20 leaves 20000 of the scheduled 35000. A future residual uses the existing scheduled occurrence ID. The partial retains its own transaction ID. The template itself is 35000. The plan's accepted 45000 leaves an independent 10000 planned extra, identified by loan and installment date. It expires at month end if unentered. The residual 20000 posts under `scheduled:car-transfer:2027-01-18` with `amount` and `scheduledAmount` both 20000 in its allocation.

```json
{
  "loanAllocations": [
    {
      "version": 1,
      "loanAccountId": "car",
      "kind": "installment",
      "dueDate": "2027-01-20",
      "amount": 15000,
      "scheduleId": "car-transfer",
      "scheduledDate": "2027-01-18",
      "scheduledAmount": 15000
    }
  ]
}
```

### B · Schedule includes the extra

Use a different schedule, `car-full`, for the same independent test. The minimum is 35000. Both the template and the accepted total are 45000. These are saved-row fragments for one partial and its residual. The example omits unrelated account, direction and category fields. Each transfer has a signed cash outflow and a positive credit.

```json
[
  {
    "id": "partial-car-full",
    "date": "2027-01-17",
    "amount": -15000,
    "loanAllocations": [
      {"version": 1, "loanAccountId": "car", "kind": "installment", "dueDate": "2027-01-20", "amount": 15000, "scheduleId": "car-full", "scheduledDate": "2027-01-18", "scheduledAmount": 15000}
    ]
  },
  {
    "id": "scheduled:car-full:2027-01-18",
    "date": "2027-01-18",
    "amount": -30000,
    "scheduleId": "car-full",
    "scheduledDate": "2027-01-18",
    "loanAllocations": [
      {"version": 1, "loanAccountId": "car", "kind": "installment", "dueDate": "2027-01-20", "amount": 30000, "scheduleId": "car-full", "scheduledDate": "2027-01-18", "scheduledAmount": 30000}
    ]
  }
]
```

The remaining 30000 contains 20000 required and 10000 scheduled additional principal. The extra shares the occurrence key. No new extra event, separate principal-only choice or second charge is generated. Before entering the residual, test crossing January 31. The explicit 10000 remains scheduled pending review, while lender arrears are only 20000. If kept after month end the 30000 still consumes the original occurrence, with the last 10000 going to principal. Paying just the required remainder resolves this occurrence for 20000 with explicit confirmation. Skipping leaves the unpaid 20000 minimum open. The next full template stays 45000. Test retry, rematch, undo, sync and Fresh Start before and after the residual.

<a id="charges"></a>

## Component identity and reconciliation

For a planned installment, emit at most one generated debit per missing component. Use `loan-charge:` followed by the 64 lowercase hexadecimal characters of SHA-256 over the compact UTF-8 JSON array `[1,loanAccountId,dueDate,component]` using Rust `serde_json::to_vec` with no trailing newline. Use `interest`, `fees`, `escrow` or `unclassified` as the component. Each generated debit has one nonzero component and the existing `loanInterest: true` marker. Group related entries for display. For a combined bank statement row, retain its real ID with the full breakdown. A planless calendar-month charge keeps its old identifier.

| Test vector for car due 2027-01-20 | Digest after the prefix |
| --- | --- |
| interest | `e215511a324c5a4bdc4f3854a6af483c7db29b33f6e418f0e5552977a46d882b` |
| fees | `f374a6258567691b80f36a9e5145d9d4653c17b76e0337ed163350ddcde81465` |
| escrow | `b8383d3984e9546f9361d487642d1e74a7d1795288cceccba6bee3dd2d292bf2` |
| unclassified | `c52522eaca0cae400be017ccb452b0f4c56faf6c7b89a02dd6c0595981645759` |

Index confirmed components across generated, statement, sibling, waived and capitalized evidence before generating anything. A matching ID and identical fact is a retry. A different fact with the same ID, partial overlap with existing coverage or an ambiguous combined charge needs review. Never overwrite or silently append a second charge. A correction to an estimate uses the original key. Reconcile later statement evidence in a single previewed replacement, preserving the real entry and its bank identity and removing the superseded estimate only after approval. Retain an independent adjustment if the lender actually billed one.

**Deleting an estimate.** A standalone delete opens the missing-charge review. Require a confirmed replacement or an explicit component waiver before removing a still-required estimate. Record the waiver in `periodAdjustments` in the same undoable edit and preserve it across sync and Fresh Start. Cancel leaves the debit intact. A reversal of the underlying payment can remove an unneeded estimate after impact review without waiving a future payment. If another writer deleted a charge without evidence, show a repair and suppress automatic regeneration until resolved. Exercise a later partial, undo, redo and resync in X21.

<a id="merge"></a>

## Atomic merge and consent

1. Extend the [transaction group](../../../crates/urbudget-core/src/sync_merge.rs#L109) for a record with loan evidence on **any** side. Include existing money fields, `date`, `loanAllocations`, `loanCharge`, `loanInterest`, `scheduleId` and `scheduledDate`. A split's data already moves with `splits`. Compare absent, removed and present metadata. Scope the extra grouping to affected rows. Merge memo and independent label edits by stable ID as in [section 5.1](2026-12-17-urbudget-implementation-plan.md#s5-1). Revalidate before choosing an entire side and after composing the result.
2. Resolve each conflicting category's funding membership as one [local or cloud choice](../../../crates/urbudget-core/src/sync_merge.rs#L27), before ordinary per-record acceptance can split it. Include the category goal and target, all changed loan funding links touching this category on any side, and any dependent changes to other goals or schedules. Collapse overlapping moves into one connected conflict so two answers cannot claim the same link. Fingerprint base, local, cloud and all dependent fields. Show both coherent outcomes, including any links removed. Do not also prompt on individual fields in that group.
3. Detect coverage conflicts across otherwise distinct transaction IDs. In particular, match versus auto-post, an extra waiver against a full payment and two schedules claiming one due period require coverage review. Permit distinct confirmed partial transfers. On sync retain independent ledger facts when a recalculated allocation overlaps a saved charge. Flag the loan for the section 9.6 repair review and block only unsafe automation. Never deduplicate merely by period or rewrite a saved charge during merge. Before committing, validate every reference against the chosen ledger and re-evaluate F05, repayment, loan and funding invariants. Use the same checks for import, direct patch, recovery, undo and redo.
4. Test malformed or unsupported records, duplicate IDs, repeated Fresh Start, conflicting amount and cost edits in both directions, different schedule days, replan after early entry, component correction, verified statement matching, shared consent rollback and old writer refusal. Run X05, X08, X13–X14 and X19–X23 in the [acceptance matrix](2026-12-17-urbudget-implementation-plan.md#s11-3).

### X19 · Two independent links to the same category

Start with an eligible category C, two existing plans X and Y and no funding links. Local confirms C for X alone. Cloud confirms C for Y alone. Construct the two possible results before validating the merged budget.

| Answer | Confirmed C members | X funding | Y funding |
| --- | --- | --- | --- |
| `local` | [X] | C | Restore base, unlinked here |
| `cloud` | [Y] | Restore base, unlinked here | C |

Take the chosen side's membership and restore the losing side's conflicting link fields to their base values when absent on the chosen side. Restore the associated target and link state consistently if the base linked another category. If a loan is new on the losing side, keep its otherwise valid independent terms with funding disabled. Preserve independent payments and valid defaults. If a valid detached result cannot be constructed, extend the reviewed unit to the dependent records before offering answers. A no-base merge cannot guess removed links. Show the two validated arrangements and retain each losing version for recovery.

With an existing approved member Z, the respective answers are [X, Z] and [Y, Z]. Validate exact equality between the sorted goal members and `fundFromCategory` records on every write. Test wildcard answers, stale fingerprints, both merge orders, unchanged binding on cancel, unrelated edits and a second sync without new conflicts.

**Combining after sync.** Finish the selected merge first. **Share this payment category** is then a new ordinary plan edit against the current revision. Preview the exact new membership, schedules and amounts, obtain fresh consent, apply any required upgrade checks, and commit once with its own undo. Cancellation or undo leaves the selected sync outcome intact. There is no combined sync answer.
