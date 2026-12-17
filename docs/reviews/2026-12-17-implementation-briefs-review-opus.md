# Review: implementation briefs

Review of [`docs/plans/2026-12-17-implementation/`](../plans/2026-12-17-implementation/README.md) (README, ten briefs, `loan-records.md`, `review-decisions.md`) · 17 December 2026 · Opus

Checked against `origin/main` at `a58384e`, which is still the tip. Line numbers are main's, and paths are from the repository root. The briefs and the plan are unchanged.

## Summary

**Ready to hand off after two fixes to the loan contract (section 1).** The briefs, the board and the decision record are sound. The rest can be fixed as the work starts.

What holds:

- **The earlier review's four blocking items are answered:**
  - 1.1: `loan-records.md` is a real data contract.
  - 1.2: consent is stored as `loanAccountIds` on the `LOAN` goal.
  - 1.3: one publication window across the stores, with **Later** and the lockout stated. This is one of the two options the review offered.
  - 1.4: B03 now has a 0–3 day window and defined merchant evidence.
- **The plan matches the decisions.** It was updated at the same time as the briefs:
  - 5.2 splits F05 (upgrades) from F11 (never upgrades).
  - 5.2's Distribution paragraph covers store timing.
  - 8.1 has the B03 decision table and day-by-day expectations.
- **Links.** Every code link in the folder points at the line it describes. Every link into the plan lands on an anchor that exists.
- **Charge IDs.** The three SHA-256 vectors recompute exactly from `[1,"car","2027-01-20",component]`. A `loan-charge:` ID is 76 bytes, inside the 100-byte ID limit (`crates/urbudget-core/src/domain.rs:157-159`).
- **Check ownership.** The 92 primary checks cover 36 A, 6 C, 12 L, 23 X, 8 B and 7 F. Each plan ID is owned by exactly one brief, and the README's totals add up.
- **Files.** Every file a brief names exists on main.
- **Decision-record claims hold.** For example:
  - The desktop schedule timer skips a run while a form is dirty or editing (`desktop/src/useBudget.ts:599-600`).
  - The first Forecast point includes events dated on the start day (`desktop/src/reports/Forecast.tsx:103-106`). Moving overdue items to today would lower it.
  - Both phones have the automatic-entry switch.

## 1. Fix before handing off

Both items are in `loan-records.md`. It says to implement its fixtures before any writer, and once a budget upgrades, what's written is permanent.

### 1.1 Two offline links to one category can't be resolved as written

Merge step 2 says: for simultaneous first links to the same category, "show both arrangements plus a combined preview that needs fresh consent." Two problems follow.

**A combined answer doesn't fit sync's conflict model.** A conflict is answered "local" or "cloud" (`crates/urbudget-core/src/sync_merge.rs:27-35`). A combined arrangement is a new edit, with its own consent and possibly the first-adoption prompt. It isn't a merge answer.

**Today's merge would fail on this case, and sync of that budget would stop.** Device A links loan X to category C and device B links loan Y to C:
- Each loan record changed on one side only, so each is accepted without a question. Loans merge by account (`sync_merge.rs:1060`).
- Only C's `goal` field conflicts.
- Whichever side wins the goal, the other loan still has `fundFromCategory: true` pointing at C. The derived set {X, Y} then differs from the recorded set.
- The contract requires those sets to match at every write, and a merged budget is "checked like any save" (`sync_merge.rs:17-18`). So the merge errors.

**Change:**
- Make one conflict per category. It pulls in every loan whose link to that category changed, like the month-assignment conflict domain (`sync_merge.rs:9-10`).
- Spell out what each answer does. "Local" keeps A's set and returns Y's link to its base value. "Cloud" does the reverse. The other version is kept for recovery.
- Combining both is an ordinary edit afterwards, with fresh consent.
- Add the expected result of each answer to the "two offline loan links" fixture.

If this should follow the "sync never asks" rule used for labels, resolve it automatically instead: keep the cloud's set, return this device's link to its base value, keep it recoverable and show a notice. Either way, write the outcome down.

### 1.2 `scheduledAmount` is undefined when the schedule includes the planned extra

The contract's only fixture uses the plan's example IDs (`car`, `car-transfer`, 18 and 20 January) but says the schedule is 35,000. In the plan's own example (9.4), `acceptedMonthly` is 45,000, so the linked schedule normally carries a planned extra.

Section 9.5 describes that harder case: a 150 partial against a 350 minimum leaves 200, and "the other 100" stays "planned separately". The contract doesn't say:
- whether a 15,000 partial consumes the minimum part of a 45,000 occurrence first, and so what `scheduledAmount` records
- whether the residual posted under the canonical `scheduled:car-transfer:2027-01-18` ID is 20,000 or 30,000
- what identifies the leftover 10,000 extra, and whether it expires at month end like an unscheduled extra

**Change:**
- Add a second fixture with a 45,000 schedule and a 15,000 partial. Show the stored allocation, the residual posting and what happens to the extra.
- Give the existing fixture its own IDs, or say it's a schedule without an extra.

## 2. Should fix

### 2.1 The dependency column understates what three briefs need

The board's "Needs for integration" column doesn't match the briefs' own text:

| Brief | Board says | The brief also needs |
| --- | --- | --- |
| 03 | 01 | 02's eligibility contract and 05's remap preview |
| 04 | 01 | 03's pair resolver and merchant evidence, and 05's partial-payment and coverage checks ("ask 05 ... before writing") |
| 08 | 02 and 03 | 05's loan projection (`project_loan`, loan row actions) |
| 02 | 01 | 05 on payment-source removal |

The four-agent schedule also has gaps:
- **09 is built during the release stage.** Agent B starts widgets only in stage 4, "Integration and release checks". 10's final privacy pass (Agent C, also stage 4) has to come after the widget surfaces exist.
- **F18 and 10 could start earlier.** Brief 09 says to start F18 and cached-payload tests immediately, and brief 10 says to start at baseline. The table puts them in stages 4 and 3.

**Change:**
- Correct the column.
- Move F18 and 09's payload work to stage 2 or 3.
- Say that 10's final audit runs last.

### 2.2 The as-of day has two owners

Brief 05 step 1 says "add the new day context beside the month API". Brief 07 step 1 says "thread the actual local day through range calculation". The board gives `engine.rs` to 07, and 01 must put the day into preview keys.

**Change:** name one owner for the calculation context in 9.5 (`viewMonth`, `asOfMonth`, `asOfDate`). For example:
- 05 publishes the type.
- 07 threads it through `calculate_at`, ranges and Quick assign.
- 01 adds it to cache and consent keys.

### 2.3 Brief 06 misses two iOS loan surfaces

The iOS loan register card opens the editor and the payment sheet from `ios/UrBudget/Screens/Transactions/TransactionsList.swift` (state at `:350-352`, sheets at `:509-510`, `loanPayment` at `:925-929`). The Budget side has `CategorySheet.swift:187` `loanSection`.

Brief 06 names only `LoanPlannerView.swift`, which holds `LoanEditor` at `:248` and `LoanPaymentSheet` at `:902`, plus `PlanningMath.swift`. L01 requires every entry point to agree.

**Change:**
- Add `TransactionsList.swift` to 06.
- Note that `CategorySheet.swift` goes through 07 as its integrator.

## 3. Minor

- **Charge vector.** Add the `unclassified` vector: `c52522eaca0cae400be017ccb452b0f4c56faf6c7b89a02dd6c0595981645759`.
- **Deleting a generated charge.** Say what this does. It should record a waiver or raise the missing-charge review. As written, a later partial payment for the same period finds no coverage and generates it again.
- **Fresh Start history drops unnamed keys.** `History` has only `bankImportIds` and `loanInterestMonths`, with no catch-all (`crates/urbudget-core/src/fresh_start.rs:56-63`). Add `loanPeriods`, and a catch-all if "retain unknown extra keys" is meant to hold there too.
- **Bank candidates point at a leg by position.** `Candidate` carries `split_index` (`crates/urbudget-core/src/bank_import.rs:716-719`). The contract forbids carrying a tag by position. Have candidates carry `legId` when the leg has one; otherwise keep the index bound to the revision.
- **"Original bank wording of a previously confirmed occurrence"** (8.1) is stored today as `importedPayee` (`bank_import.rs:1169`, `:1356`; `sms_import.rs:590`). Name it, so 04 doesn't add a second field.
- **Store-lag reasoning.** The decision record says a server flag "would not cover offline adoption". A flag that is closed until read would block it, which is the safe outcome. The decision stands on its other reasons, so reword or drop that clause.
- **Shared-file table gaps:**
  - `crates/urbudget-core/src/reimburse.rs` belongs with 03.
  - `crates/urbudget-services/src/assistant/` covers 08's reads and `project_loan`, and 03's and 01's proposal paths.
- **Unclear handoff wording** in the README: "exchange one A4 receipt with 08" and "single-line selection". Say "the A4 fixture" and what selection means.

## How this was checked

- **Fetched `origin/main`.** It is still at `a58384e` (PR #113).
- **Read all 13 files** in the folder, and plan sections 5.2–5.5, 8.1 and 9.4–9.6 as they now stand. The plan is 1,143 lines, last changed at 02:51 alongside the briefs.
- **Links:** resolved every code link with `git show origin/main:<path>` and printed the target line. Checked every plan anchor against the plan's `<a id>` list.
- **Test vectors:** recomputed the SHA-256 values from compact JSON, which matches `serde_json::to_vec` for these ASCII IDs.
- **Check ownership:** parsed every brief's primary checks against the IDs defined in the plan.
- **Code checks on main:**
  - the domain structs and the ID limit
  - `sync_merge.rs`: header, conflict model, transaction group and loan kind
  - `schedules.rs`: occurrence IDs and the `Schedule` struct
  - `fresh_start.rs` history
  - `bank_import.rs`: candidate detail and `importedPayee`
  - the desktop timer and Forecast projection
  - the iOS loan screens
