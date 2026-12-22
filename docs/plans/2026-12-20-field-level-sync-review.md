# Field-level sync release review

20 December 2026 · Working tree based on `fd2641fd` · [Previous review](2026-12-20-automatic-sync-recheck.md) · [Merge policy](../../web/SYNC_V2.md#automatic-merge-policy)

**Hold real-time rollout.** Two current clients can save independent changes to a purchase, agree that sync succeeded and leave the wrong amount in the register. A separate bank-match collision prevents later purchases in that budget from reaching peers. The most important failures also occur without live notifications. They affect ordinary sync whenever two devices save against the same older version.

The [repository configuration](../../web/wrangler.jsonc#L55) leaves live notifications and fast saves off. This review used local services and synthetic data. I did not query or change production. No application behavior changed.

## What a field change actually does

1. The [writer](../../crates/urbudget-services/src/cloud/sync.rs#L157) sends an encrypted budget checkpoint together with a [description of net edits](../../crates/urbudget-core/src/sync_changes.rs#L164) since its parent. A new incarnation or very large update may carry a checkpoint alone. Editing and reverting a field within one batch leaves no net edit.
2. The [v2 reader](../../crates/urbudget-services/src/cloud/v2.rs#L2545) can use the supplied description for a direct successor. A client that missed versions derives changes from the common version. This is useful for recovery and backwards compatibility.
3. For a record edited on both sides, [changed_keys](../../crates/urbudget-core/src/sync_changes.rs#L133) verifies coverage against the checkpoint and returns the names of changed top-level properties. If coverage fails it derives those same keys. The [merger](../../crates/urbudget-core/src/sync_merge.rs#L683) then applies separate rules for groups, lists and nested data. For example, a change describing only `accountId` can win an entire group containing `amount` and `splits`. A precise description does not guarantee a precise merge.

I replayed 16 sets of saved inputs through the Rust merger, both orders, with the exact, absent, empty and opposite side's descriptions. All 128 calls agreed within their respective groups of four, including the rejected bank claims. In all 14 cases that converged, the direct replay of the observed order reproduced the entire budget on the three clients. The other two traces hit the same bank-claim error. The fallback protects against an inaccurate description. The client rules themselves explain these failures.

## Findings

Amounts below are in minor units. A and B start from the same saved version. C is a third reader. The tests check both publication orders and include an independent purchase from each writer.

### 1. Critical · A move or a split edit can undo an amount correction

Start with a cash purchase for −100 in checking. A moves it to savings using `saveTransaction`. Its change description contains only `accountId` for this purchase. B corrects the amount and its single line to −210. Neither account has special restrictions. The intended combined result is −210 in savings.

| First accepted | Last accepted | Actual result | Lost edit |
| --- | --- | --- | --- |
| A | B | −210 in checking | The move |
| B | A | −100 in savings | The correction, leaving the balance 110 too high |

With live listeners and again with notifications disabled, all three clients ended with empty queues. C retained the result after restart. The same problem affects an ordinary two-line purchase. A reclassifies the first line from food to fuel. B changes the second line from −40 to −150 and updates the total. The earlier edit vanishes. This also happens with durable line IDs if B reorders the lines. With stable IDs and unchanged order both edits survive.

The [transaction group](../../crates/urbudget-core/src/sync_merge.rs#L177) deliberately couples financial fields. The [distribution helper](../../crates/urbudget-core/src/sync_merge/edits.rs#L170) exits on an account change, an unkeyed multi-line split or a change of index for a keyed line. [Ordinary splits](../../crates/urbudget-core/src/split_identity.rs#L9) have no universal ID. The group protects totals, but it also allows an untouched value to win.

**Release test** — Keep the complete amount distribution balanced. Apply compatible account changes independently and revalidate the resulting posting. Give new split lines durable identities, follow them through reorders, and combine older lines only where correspondence is unambiguous. Check account balances, category spending, line identity and order in both directions.

### 2. High · Categorizing a purchase can undo reconciliation

A reconciles a separate account with opening balance 100,000 and one cleared purchase for −100 to a statement balance of 99,900. This uses the real reconciliation command and requires no adjustment. B changes only that purchase's category. With A first the purchase ends up cleared and recategorized. With B first it ends up reconciled in the old category. Neither the amount nor the account changed.

The [clearing helper](../../crates/urbudget-core/src/sync_merge/edits.rs#L135) skips transitions involving reconciliation, and the [distribution check](../../crates/urbudget-core/src/sync_merge/edits.rs#L187) refuses the status difference. This leaves the category and reconciliation in the same group.

**Release test** — Preserve reconciliation and the new classification in both orders when statement facts are unchanged. Test a real change to the reconciled account or amount separately. Reconciliation must remain tied to the posting it proved.

### 3. High · A split transfer can keep a bank match for the wrong amount

A matches an OFX credit of +100 to the savings leg of a split purchase. B corrects that leg from −100 to −210 and the parent from −160 to −270. The other expense stays −60. In both orders the new transfer is marked cleared, the +100 row stays attached and the next import on C skips it as a duplicate. The final ledger has no corresponding +100 credit.

[Split matches](../../crates/urbudget-core/src/bank_import.rs#L1958) store evidence on the line and [parent](../../crates/urbudget-core/src/bank_import.rs#L2003). The [correction check](../../crates/urbudget-core/src/sync_merge/edits.rs#L244) looks for a newly created parent `bankImportMatches` object. [Clearing replay](../../crates/urbudget-core/src/sync_merge/edits.rs#L83) then follows the same leg without checking the matched amount.

**Release test** — Revalidate each claim against the final account, leg, amount and source evidence. Remove invalid evidence from all indexes and undo only its inferred clearing. Keep explicit clearing and unrelated matches intact. Repreview the original credit after restart.

### 4. High · Two transfers claiming one bank row can block the budget

Two pre-existing transfers are valid candidates for the same OFX row. A matches it to the first, B to the second. The later publisher repeatedly reports `Two entries claim the same bank transaction.` After restart, unlock and another unrelated purchase, that purchase was still pending only on the blocked device. The other two devices retained the first publication. This persisted in both orders, including a run with live delivery off. No local purchase was erased.

The [existing-purchase repair](../../crates/urbudget-core/src/sync_merge/ledger_review.rs#L113) explicitly excludes transfers and split transfers. Retrying unchanged inputs repeats the rejection.

**Release test** — Keep both original transfers. Resolve ownership of the exact bank row by publication order and remove only the displaced match's effects. Verify one owner, both original postings, independent clearing on the other legs, duplicate detection, and automatic delivery of the next purchase after restart. Never collapse independent entries just because date and amount coincide.

### 5. High · Different future months overwrite one another

| A | B | Observed in both orders |
| --- | --- | --- |
| Add a January 2027 target of 1,200 | Add an April target of 2,000 for the same category | Only the later publisher's month survives |
| Remove January from an existing two-month plan | Raise April to 2,500 | January reappears or April falls back to 2,000 |
| Set January 2031 expected income to 50,000 | Set June expected income to 70,000 | Only the later publisher's month survives |

The app already [sets targets](../../crates/urbudget-core/src/target_changes.rs#L280), [removes them](../../crates/urbudget-core/src/target_changes.rs#L351) and [sets income](../../crates/urbudget-core/src/ahead.rs#L214) by effective month. The [list description](../../crates/urbudget-core/src/sync_changes.rs#L70) lacks that key. The new target in the first case was described as `replace`. The [record](../../crates/urbudget-core/src/sync_merge.rs#L750) and [budget settings](../../crates/urbudget-core/src/sync_merge.rs#L1492) paths can each choose a whole list.

**Release test** — Merge targets by category and effective month and income by effective month. Preserve removals and keep each individual target and cadence coherent. Check the effective amounts before, between and after the changes, including the last row being removed.

### 6. Medium · Android can forget that a bank text was imported

Each client imports a different purchase supported by two message IDs. Before sync each second message is recognized as a duplicate on its own. Both purchases survive sync, but only two of four IDs remain. On C after restart the other second message returns `duplicate=false` and `suggestedAction=review`, even though the preview still identifies an existing purchase. I did not observe an automatic duplicate posting.

The [importer](../../crates/urbudget-core/src/sms_import.rs#L835) saves `smsImportedMessageIds` and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/BankTextsAssistant.kt#L176) reads it. The description lists added IDs, but the [settings merger](../../crates/urbudget-core/src/sync_merge.rs#L1503) gives this array no membership rule.

**Release test** — Merge individual source memberships against the common parent, respecting removals and retention. Check every source ID in isolation after restart, including one source per multi-message purchase.

### 7. Critical during a mixed upgrade · The original clearing bug can return

I ran four additional live races with one local client built from the working source before field tracking and two current clients. This was a compatibility experiment, not an inventory of deployed builds.

| Older client's edit | Older publishes first | Older publishes last |
| --- | --- | --- |
| Clear the purchase | −210, cleared | −100, cleared |
| Correct the amount | −210, cleared | −210, uncleared |

An older reader can accept the full checkpoint and publish a replacement using its previous rules. A current client downloading that accepted version cannot reconstruct which part was unintended. Both local builds identify as 1.0.20, so that version string alone cannot establish compatibility.

**Release test** — Check actual supported release builds. Before admitting concurrent writes, require a compatible merge capability for every writer or a safe migration path for stale writers. Preserve their offline edits and downloads. Exercise stale pending writes, both upgrade orders and restart. A live-socket switch alone cannot enforce writer compatibility.

## Two additional observations

- **Bank aliases.** A and B explicitly matched different OFX IDs to the same purchase. One active match remained and both rows were skipped on reimport. Distinct statement entries could be hidden. The importer also [supports multiple sources for a single movement](../../crates/urbudget-core/src/bank_import.rs#L3623). Treat this as a policy boundary until the tests distinguish aliases from two genuine statement entries. This is separate from the confirmed wrong-amount match.
- **Category order.** Starting with implicit category order, A moved fuel before food and B moved rent before bills. Only the first layout survived. The [ordering algorithm](../../crates/urbudget-core/src/sync_merge.rs#L837) chooses a sequence. If order is one preference, use the defined last-publication rule. To preserve independent moves, represent each move with a stable anchor. No money changed in this case.

## Verification and limits

| Surface | Fresh result |
| --- | --- |
| Rust workspace | 1,904 passed, 4 timing tests ignored. [Field tests](../../crates/urbudget-core/tests/sync_changes.rs) cover additions, removals, null, no-op, nested edits, account and category edits, missed versions, same-field collisions and deletion versus editing. |
| Desktop on macOS | 170 selected UI and bridge tests, 6 Tauri library tests and TypeScript check passed. |
| Apple | iPhone 18 Pro and iPad Pro 11-inch M5 simulators each ran 729 tests with 3 skipped workload checks and zero failures. |
| Android | 919 JVM tests including one skipped benchmark, zero failures. Debug app and instrumentation builds passed. The emulator passed the native sync runtime test. |
| Worker and delivery | Worker checks passed, including 466 tests. Nine standard instance runs produced 80 passing checks including repeated setup, live, off, shadow, batching at both speeds, legacy migration, 900 deterministic independent edits and a 50,000-transaction budget. |
| Previous failures | All 16 additional reruns passed. They covered opposite transfer matches, category and ordinary bank match, competing ordinary purchase claims, match versus add, reimbursement changes, unlock and downloads under throttling, and continuous writes at both speeds. |
| Current controls | Both orders preserved ordinary clearing plus amount, single-line category plus amount, payee plus memo, stable identified split lines in unchanged order, separate assignments and their history, schedule amount plus category, month notes, forecast fields and payee settings. |

The new races used three native service processes with separate SQLite stores and a local Worker with D1 and R2. Live runs held the first commit until the other device saved, then used foreground listeners. Controlled runs invoked automatic passes in a fixed order. Successful merges were checked for equality, empty queues and persisted values after C restarted. The blocked transfer test instead restarted the blocked writer and checked delivery of a subsequent purchase.

The [desktop](../../desktop/src/cloud.ts#L261), [Apple](../../ios/UrBudget/Core/SyncCoordinator.swift#L127) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/MainActivity.kt#L150) hosts wake the same native service. The new races exercised that shared path. Physical-device background suspension, Windows and Linux desktop builds, every possible combination of edits, and a deployed Worker remain unverified.

## Recommended release gate

Use one definition of identity and merge behavior for each collection in both the change writer and reader. Describe ordinary leaves, keyed records, memberships, order, and genuinely inseparable financial values explicitly. Keep the checkpoint and validate the final ledger. Preserve both independent edits automatically, with publication order deciding only a genuine collision. No sync review screen is needed.

Promote the failing cases to permanent tests. Require both orders with listeners on and off, a skipped parent, restart, and the next independent purchase. Assert balances, reconciled totals, reimport behavior and effective plan values alongside queue and equality checks. Verify supported mixed releases before enabling either flag. A clean queue and identical copies can still mean every device saved the same wrong result.
