# Shared budgets: the rules behind the code

The first build of stages 2–4 worked on its tests, and ten separate failures were then reproduced on
it. They came from rules that lived in several places at once, or nowhere. Each rule now has one home.
This page says which, so a new case is covered by the rule and not by another check.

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

**1. One table says who a field is for** (`urbudget-core/src/audience.rs`). Every field is `Shared`,
`Personal` or `Device`; a test fails when the engine names a field the table doesn't. Budget files and
their sync base stay whole. Only what goes on the wire is filtered, by the same code for a checkpoint,
a page and a key change. A field from a newer app is personal until it arrives from another member.
Loan history, month notes and the marks that stop a bank row being imported twice are shared, because
everyone's totals and imports need them. Text message ids, bank links, assistant notes and the bank's
own wording are personal.

**2. Personal data travels in the account's own record** (`sync_personal`). For each shared budget an
account has a few cells, sealed with its account key: 32 hold personal fields, one holds what the
account trusts. A write names the version it replaces, and raises a stamp that travels in the budget's
head. A device is up to date when both the version and the stamp match. Personal cells are written
before the shared page they belong to.

**3. People decide who is in; the server can only take away.** The `trust` cell lists the members and
their public keys, or, for a member, the owner's. Keys are wrapped only for people in that record, and
envelopes are opened only with the pinned owner key. Without a trust record saying so, a budget isn't
shared, whatever the server claims. An invitation carries a secret outside the server: joining proves
it, and the proof covers the joiner's key. A transfer is published by the old owner, whose envelopes
introduce the new one.

**4. Access is asked for, not remembered** (`urbudget-core/src/gate.rs`). A budget someone else shared
opens only while its account is signed in here and holds its key. The question is asked each time the
file is read or written, of one gate per data folder. Without a gate the answer is no, so the
command-line assistant mode refuses such budgets. An owner's budget never asks: sharing takes nothing
from it that a private one has. There is nothing to lock at sign-out or to unlock after. The file keeps
only the role and the grant it came with. What is kept after a read (a prepared search, a register)
comes with a `Permit` from the file and asks again on every use. Neither can be made without one.

**5. Every accepted upload answers with `acceptedVersion`.** Stored receipts are never rewritten.
Clients read it with one function, which also reads receipts from before the field.

**6. The feed speaks each client's language.** A client says what it understands
(`X-Sync-Resources: 1`). One that doesn't sees a shared budget it owns as an ordinary budget whose
content needs a newer app, so only that budget pauses, and sees nothing of budgets shared with it.

**7. Sharing can always be ended by its owner's account.** Reset, deletion and purge end it through one
step (`endSharing`), without any key. After a reset the owner's device uploads its whole copy again as
a personal budget. A device that can't open a shared budget pauses that budget and no other.

**8. One answer to "can this account sync?"** `/me` gives `sync.available`: a plan, a membership, or an
invitation this account has claimed. The apps show setup from it, and from the plan when a server
doesn't say.

**9. A saved list is only good on the terms it was read under** (`catalog_terms` in `v2.rs`). What the
app understands and what the server offers are kept beside the list. When either changes, the list is
read again.

**10. The member list always names everyone who can read**, with what each still waits for: `waiting`
(a seat not yet given), `keyed` (has the current key), `rotating` (the key is being changed). No step
acts on a list with someone missing. A hand-over ends the old invitations, and is refused while
someone waits.

## Where it is checked

`web/scripts/sync-v2-sharing.mjs` runs separate app processes, each with its own account, files and
keys, against a local Worker. Each check has its own people, so all run at once:

    node web/scripts/sync-v2-instances.mjs --sharing

`SYNC_QA_RELEASED` names a client built from the released app, for the check that it keeps syncing.
`--sharing-size 50000` with `SYNC_QA_ONLY=household` times a save on a large budget.

## Choices that are the owner's to change

* After someone is removed, the others' uploads wait until one of the owner's devices has changed the
  key, as the plan says. The check is `rotation_required` in `resources.ts`.
* Raw bank text (`importedPayee`, statement sources) is personal. It is one line each in the table.
* Someone who is removed keeps a copy of a budget only if it had edits that were never sent.
* An owner who resets sync or deletes the account ends sharing for everyone in their budgets. The server
  does not ask twice, so the screens of stage 5 must say it before the button.
* A change to only a person's own fields still sends an empty shared page: the others can tell that
  something was saved, not what.
* Budget files aren't encrypted on the device. The gate closes them in the app, not to someone who
  copies the file.
* A brand-new device can't tell that the server gave it an older trust record.
