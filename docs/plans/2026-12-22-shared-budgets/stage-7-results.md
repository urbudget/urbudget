# Stage 7 · Combined implementation and local checks

24 December 2026 · Based on `66b8fa5c` · [Plan](stage-7.md) · [Test matrix](stage-7-qualification.md) · [Action inventory](stage-7-actions.md)

**Keep admissions and public sharing closed.** The combined local candidate passes the checks below. The implementation covers the main journeys in 7A–7E. Parts of the interaction design and the physical-device qualification remain open. File conversion stays disabled.

See the [subsequent physical walkthrough](stage-7-physical.md) for device results, fixes and remaining release checks.

## What changed

| Area | Outcome | Remaining work |
| --- | --- | --- |
| 7A · Access | The library supplies groups, role labels and saved-work state. Each host refreshes its view of permissions with the library. A role change can change the register controls without changing the ledger. Rust continues to validate commands. | Exercise late replies across multiple windows, sign-out, foregrounding and account changes. Role-only tests on each host do not cover every event ordering. |
| 7B · Recovery | Retained work can be found in the library. Recovery uses the returned destination ID. A supported draft displays the amount, account and recognizable fields before a separate, explicit save to the private copy. | This is a review-and-save flow. It does not reopen an editable prefilled form. Complex forms, stale IDs, changes to existing transactions, split or repeat purchases, transfers, subcategories and unrecognized versions require manual review. Verify completeness of those summaries and late input before editor teardown. |
| 7C · Switching and controls | Personal creation remains available. Shared access is scoped to the budget. The desktop library can focus sharing for another entry while leaving the active ledger alone. Mobile menus link to the open share. Common transaction writes and account actions check access. | Complete the [per-surface audit](stage-7-actions.md), including indirect entry points. First-time promotion of an unshared budget can still use Account & sync and the picker. The two-action target is unverified. |
| 7D · Invitations | Viewer is the default. Role explanations cover history, private inputs and sender responsibility. The owner receives self-invite and duplicate guidance. The sender and guest can match a short reference even for two invitations to the same address. Guests see plan guidance. | A duplicate gives instructions rather than navigating to the pending invitation. Rehearse the QR, share sheet, locked, paused, expiry and interrupted setup paths on physical devices. |
| 7E · Interruptions | The sharing panel distinguishes pending consent, missing sponsorship and an accepted transfer. It offers the plan route when relevant. The old grant and roster checks remain. | Verify every leave, transfer, reset, conflict, offline and notification path, including prompt suppression. The panel, library and host notices still need a complete human walkthrough. |

## Recovery and compatibility

The first multi-account test uncovered an incorrect assumption. The creation receipt is consumed when the copy is opened. Using it as a persistent label made the copy lose both its number and its eligibility to resume an unfinished purchase. The catalog now records a separate device-only identity in the same SQLite transaction as publication. Acknowledging the creation receipt leaves the number intact. Deleting or enrolling the copy removes its private identity. Existing unacknowledged private results are recognized on upgrade. An older, already acknowledged result has no remaining proof and is left as an ordinary local budget. No attempt is made to infer identity from a name.

The optional draft description carries a version, stable transaction ID and amount in minor units. Existing editors keep their original records. Resume rechecks the catalog, resource access, exact editor and epoch, copy revision, account, category and transaction ID. It accepts no replacement transaction from the host. The ordinary save receipt is written with the transaction. A test deliberately fails checkpoint deletion after that commit. Restart finds the receipt, blocks another posting and retries cleanup. The transaction appears exactly once. These are additive local catalog and editor changes. The invitation format, sync protocol and installed ledger format are unchanged.

## Local results

| Check | Result | Evidence boundary |
| --- | --- | --- |
| Rust core, services and library integration | 1,454 + 422 + 8 passed, 4 ignored | Includes catalog upgrade, migration replay, receipt and cleanup interruption. |
| Desktop | 1,864 passed, 1 skipped. TypeScript reported no errors. | React tests, test engine and a local Chromium capture with synthetic service responses. No native Mac pointer or secondary-window claim. |
| Android | 965 passed across 107 suites | Offline debug JVM suite with Compose compilation. The separate native build task was excluded. No installed Fold build on this pass. |
| Apple | Unsigned iPhone build succeeded. 747 passed, 3 skipped on an isolated iOS 27.0 iPhone simulator. | The first simulator launch failed before tests started. Waiting for boot and rerunning the same test products succeeded. No physical iPhone or iPad result. |
| Localization | 6,022 shared strings across 13 translations agreed. All 3,697 compiler-extracted Apple strings matched their catalogs. | Checks assets and coverage. Translation quality, RTL layout and large text still need a visual pass. |
| Local service processes | 24 distinct scenarios passed after selecting the correct compatibility fixtures | Separate Rust processes, synthetic accounts and loopback Workers. The browser screenshots are separate UI evidence. |

**Key scenarios**

- **A01–A03 and B01–B04**. The test started with two existing transactions. A viewer became an editor, checkpointed 8 cents and lost editing access. The process restarted. A recovered copy kept the draft, a second restart preserved the review, and Save added one negative 8-cent entry. Another restart and a repeated request did not add a second one. After promotion the same person saved 962 cents offline and was removed. A separate copy already contained that purchase with no new draft. Both copies had three transactions and distinct durable numbers. The owner's budget retained two. The two deliberately interrupted steps used process restarts and a database error. The full crash matrix is wider.
- **B05–B07, D01–D07 and E01–E04**. Other tests covered lost responses, locked removal, a missed demotion, fresh invitations, joining before setup, stale grants, leaving, handover, passphrase loss, private inputs, a waiting version, a shared household and membership consistency. Two invitations with identical roles were opened in reverse order using both the message and link. The references matched, the names remained private and neither preview joined a budget. These checks cover parts of the matrix.
- **F01–F02**. Locally compiled QA readers from `6353eee2`, `58125b25` and `66b8fa5c` exercised old files, continued private sync, pending edits, reopening and downgrade. The pre-journal rejection case initially used `66b8fa5c` incorrectly. That reader already supports the journal. Its compatible restart test passed. The older-reader rejection and explicit downgrade rehearsal passed with the parent of the journal change, `99cf1950`. No product check was relaxed.
- **F03**. Catalog coverage and synthetic desktop rendering only. Screen readers, larger type, reduced motion and physical accessibility actions remain to be tested.

## Reproduction and release decision

The new service scenarios live in [sync-v2-sharing.mjs](../../../web/scripts/sync-v2-sharing.mjs). Build the debug `sync_qa` example with the keyring feature and use a free local port. Set `SYNC_QA_LOCAL_BINARY` to the resulting executable. Leave `URBUDGET_QA_URL` unset. Use the loopback harness with separate synthetic stores.

```sh
SYNC_QA_ONLY="saved work distinguishes" node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture
SYNC_QA_ONLY="simultaneous invitations" node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture
```

Before any rollout, repeat the three physical role rotations on this exact candidate, including cold starts and a Fold resize during demotion. Compare against the [original walkthrough](stage-7-review.md). Finish the remaining action and interruption checks, test installed upgrades on supported hosts, measure navigation with the same 50,000-transaction fixture and run the unassisted pilot. Endurance runs from other revisions provide no qualification for this candidate.
