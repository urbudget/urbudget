# Shared budget protocol

The [Stage 4.5 integration review](stage-4.5-integration.md) records the local test results and open release checks.

## What went wrong, by cause

| Cause | What people saw |
|---|---|
| Nothing said who each field is for. The upload had its own list, apart from the engine's fields. | Month notes missing for others; the owner losing import history, bank links and assistant notes; whole-budget uploads for one edit |
| The server's list of members decided who got the key. | A changed server record was enough to hand a budget to a stranger |
| Access was a copy written into each budget file. | A budget still readable after sign-out or a lost key; edits saved by someone removed; unsent work lost |
| An upload's receipt changed shape once its budget was shared. | One lost reply stopped every budget from uploading |
| The change feed sent new kinds of events to apps that don't know them. | Released apps stopped syncing everything once an account shared |
| Ending an account, a key or a budget needed the sharing key. | A lost passphrase left no way out |
| "May this account sync?" was answered in five places, by subscription only. | A guest couldn't set up sync |
| A saved list of budgets was trusted after the server's terms had changed. | A device updated from an older app couldn't open a shared budget |

## The rules

**1. Field visibility.** The [audience table](../../../crates/urbudget-core/src/audience.rs) applies to checkpoints, edits and key changes. Month notes, loan history and the identifiers needed to match bank rows belong to the budget. Text import history, bank connections, assistant notes and original bank wording belong to each person. Source exports stay on the device. The filter also separates nested connector data and restores personal fields by record identity where available.

**2. Personal records.** Each account seals its own record in `sync_personal`. Up to 32 cells hold personal fields and one holds trust decisions. A write names the version it replaces. The head carries the latest stamp, so a device checks both the shared version and the personal stamp. A writer saves personal changes before publishing the corresponding shared page.

**3. Approval and invitations.** An unlocked owner promotes an active private head by its local `budgetId` and `uid`. The [owner record](../../../crates/urbudget-services/src/cloud/v2/sharing/trust.rs) binds the approved alias and grant to the account and UID. Only the owner’s devices can open that account’s record. A recipient needs the invitation text, which includes the pinned owner contact and a secret delivered outside the Worker. To join, the recipient proves possession for this budget, grant, account and key. The owner checks the proof, expiry, roster and contact before issuing an envelope. Enrollment can continue on a second owner device. A handover requires the previous owner’s introduction. An owner names the intended account email. The Worker matches that address at preview, claim and acceptance. The preview shows the sender and role. Rust checks the owner contact against the privately delivered code. An unlocked recipient must also open the current envelope before taking ownership. Protect the invitation like a bearer credential. See [Stage 5](stage-5.md).

**4. Reading shared data.** Every shared file, including the owner’s, needs a signed-in account with a usable credential and the current verified key. The [file gate](../../../crates/urbudget-core/src/gate.rs) also checks prepared searches and registers when reused. A removed file stays closed. Private budgets remain available offline. A host without a gate cannot read shared content.

**5. Upload acknowledgments.** The Worker stores the accepted version with the immutable receipt. A current client also understands older receipts containing a private head. Conflicting versions fail validation. Another device sharing the budget between commit and acknowledgment cannot change the answer.

**6. Older clients.** Current clients send `X-Sync-Resources: 1`. A December client sees a shared budget it owns as needing an upgrade. Guest aliases stay hidden. The Worker translates or omits membership events the older reader cannot parse. A client upgrade changes the catalog terms and forces a fresh read.

**7. Ending sharing.** An authenticated owner can trash a shared budget while locked. A key reset or account deletion requires the current `sync.ownedShares` from the account overview if the owner has shared budgets. The Worker checks `closeOwned` against the owned UIDs, rosters and key epochs. A stale confirmation fails. Reset preserves a retained local owner copy as a private budget. These operations cannot restore data that exists only under a lost key.

**8. Sync eligibility.** The Worker returns `sync.available` for subscribers, members and people who claimed an invitation. The three clients fall back to the plan flag when talking to a server without that field.

**9. Revocation and recovery.** The [access transition](../../../crates/urbudget-services/src/cloud/v2/sharing/access.rs) checks the previous grant and write revision. A missed demotion still fences pending edits. Before advancing the cursor, the client freezes the old file and protects unsent changes and drafts with a device vault key. Recovery needs the same unlocked account and creates an independent local copy. A committed upload whose reply was lost needs no recovery copy.

**10. Maintenance.** A roster distinguishes members waiting for admission, members with envelopes and resources needing rotation. A handover ends previous invitations and waits for pending admissions. After removal an unlocked owner device must issue the next key before other members can publish again.

## Where it is checked

`web/scripts/sync-v2-sharing.mjs` runs separate app processes, each with its own account, files and
keys, against a local Worker. Direct database fixtures run separately from concurrent app writers.

    node web/scripts/sync-v2-instances.mjs --sharing

`SYNC_QA_TAGGED` names the shipped December snapshot client at `6353eee2`. The older test variable `SYNC_QA_RELEASED` names the intervening effects-capable build at `58125b25`. Supply both to check each upgrade boundary.
Use `SYNC_QA_ONLY="timed saves"` and `--measure-shared --sharing-size 50000 --accounts 3 --samples 20` to measure when both peers apply a save.

## Limitations

* An update containing only personal data still produces an empty shared page. Other members can observe that a save occurred.
* Local working databases are plaintext. The app gate controls access through the app. Recovery archives have separate protection.
* A brand-new device can't tell that the server gave it an older trust record.
