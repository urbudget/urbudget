# Stage 7 · Qualification and usability tests

**Partly exercised.** See [local results](stage-7-results.md) and [actions by role](stage-7-actions.md). [Plan](stage-7.md) · [Prior evidence](stage-7-review.md) · [Existing compatibility gates](testing.md)

## Test setup

Use three isolated accounts, distinct app IDs and a local relay with disposable data. Use a fourth account for wrong-recipient checks. Give each account its own private budget, including one with the same name as a shared budget. Include a second installation of one account, device-only data and an older app upgrade fixture. Start with two known shared transactions. Record starting IDs, counts and balances privately. Compare each device with the expected contents and current membership after each transition. Check hidden personal fields separately.

Run the following rotation on actual devices. Each row includes a second pass with editor and viewer exchanged so both invitation routes run in all six owner-recipient directions. Exercise both Fold screens and a physical fold during confirmation, waiting and editing. Test a guest with no existing budget and no plan as well as a paying guest with other budgets.

| Owner | First editor | First viewer | Also check |
| --- | --- | --- | --- |
| Mac | Fold | iPhone | Both phones join before sync setup. Owner offline after issuing invitations. |
| Fold | iPhone | Mac | Resize while viewing the roster. Desktop keyboard and second window. |
| iPhone | Mac | Fold | Offline save, removal, cold launch and recovery. Repeat with each device as the offline editor. |

Re-run applicable host cases on iPad split view and installed Windows and Linux desktop builds. Check macOS and mobile on supported older and current OS versions. Label physical, simulated, automated and unavailable coverage separately. A native control test cannot prove a real camera scan or an unassisted task.

## Required journeys

Each row is a family of cases. Run each alternative separately from a known state. Record the owner view, affected person's view and an unaffected third account. Use synthetic screenshots with invitation codes, QR images, addresses, credentials and recovery secrets excluded or obscured.

| ID | Action and interruption | Pass condition |
| --- | --- | --- |
| A01 | Promote a viewer with a report, sidebar and second window open. Deliver an older read last. | All labels and controls agree without navigation. No balance change is required. Old results cannot undo promotion. |
| A02 | Demote during transaction entry, at Save and behind an open confirmation. Repeat with a backgrounded device. | No write under revoked authority. A committed edit is accounted for once. A retained draft is reachable. Stay on the readable budget. |
| A03 | Remove and re-invite the same person. Submit an earlier dialog and return a late success after switching accounts. | The old grant cannot act on the new membership. No navigation, text, roster or financial data crosses accounts. |
| B01 | Type $0.08 without saving. Wait for checkpoint, then demote. Review, cancel, restart, resume and explicitly save. | Readable draft, correct amount and fields. No entry before Save. Exactly one new private entry after Save. Shared total unchanged. |
| B02 | Save $9.62 offline. Remove access on another device. Reconnect and restart twice. | Open the right device-only copy directly. It contains the two original entries and one $9.62 purchase. Both peers retain only the originals. No new purchase form. |
| B03 | Recover twice from one incident. Repeat with a second incident for the same named budget. | Same incident returns one destination. Distinct incidents remain distinguishable. A missing destination gives a truthful recovery path. |
| B04 | Kill the app before and after withdrawal persistence, copy creation, receipt persistence, draft commit and cleanup. Retry with disk full. | Reopen twice. No silent loss, false success, duplicate recovery or replay. A failed operation retains available work and an actionable reason. |
| B05 | Lock during removal. Reopen under the wrong account, then the right account. Test previous recovery credentials and an unavailable OS key store. | No sensitive details before authorization. Correct account can follow the supported unlock path. Cancellation leaves the record intact. |
| B06 | Try old transaction, split, transfer and non-transaction drafts. Remove a referenced category. Open an unsupported future draft. | Revalidate references, require review when the baseline differs, preserve unsupported drafts and offer safe next steps. No raw fields or automatic Save. |
| B07 | Remove a person with a different personal budget open. Repeat without retained work and with no other budget. | Unaffected editor stays open. Affected person gets a clear library or empty-state explanation with Create and Join. No false first-run flow. |
| C01 | Create, rename, reopen, back up and switch personal budgets as guest. Toggle device-only storage. Sign out and back in. | Personal controls follow the selected budget. No accidental promotion or cross-budget write. Correct content survives cold launch. |
| C02 | Open all write entry points as viewer. Retry as editor and owner. Test a stale keyboard action and a queued widget action. | Only authorized operations are offered. Reading, filtering and navigation work. Stale actions end in localized guidance. |
| C03 | Navigate Plan Ahead, Reports, Accounts and a long register. Scroll and switch months while remote changes arrive. | Preserve scroll, selected month, input, open detail and budget identity. No reanimation of unchanged content or extra ledger load for a role-only event. |
| D01 | Start at the budget title. Try an ineligible, device-only, out-of-date and eligible budget. Cancel promotion, then confirm and exit before inviting. | Correct prerequisite and return route. Warning explains history and older apps. No new member has access after promotion alone. |
| D02 | Invite each role, then try self, invalid, duplicate, already joined, long and similar addresses. Fill the seven other places including pending invitations. | Correct role, distinguishable addresses, specific owner guidance and a truthful capacity message. No unintended replacement. |
| D03 | Copy or share, cancel handoff, show again, scan on another physical device and deny camera permission. Try cold and warm link entry where supported. | Explicit private delivery. No false sent status. Paste works without camera permission. No acceptance from merely opening a link. |
| D04 | Invite the same address to two budgets with identical roles. Preview both in reverse order while signed out. Test the wrong account and switch. | Recipient can confirm which invitation to use or is directed to verify privately. No incorrect membership or name disclosure. |
| D05 | Back out of preview, cancel decline, decline, withdraw, reuse and reissue. Test just before and after seven-day expiry using a fixture clock. | Back preserves the invitation. Decline and withdrawal invalidate only that invitation. Both sides agree. A fresh invitation works. |
| D06 | Join with no plan before setup. Interrupt before claim, after claim during recovery acknowledgement, after acceptance but before reply and while the owner is offline. | Resume the right step. Allow a valid same-account claim retry before acceptance. No purchase detour, repeated membership or skipped recovery acknowledgement. Only show Joining to the owner after acceptance. Open appears when locally readable. |
| D07 | Race withdrawal against acceptance, pause admissions and lose connectivity after issuing the invitation. | Reconcile against current membership before retry. No duplicate invitation, contradictory success or stale confirmation. Existing authorized exits remain reachable. |
| E01 | Offer ownership to a free, lapsed, eligible or locked guest. Cancel from each side. Interrupt after consent and retry. | Both parties see prerequisites, who pays, pending state and outcome. Exactly one owner after convergence. Former owner loses access on completion and can return only via a new invitation. |
| E02 | Edit different fields, then the same field, on two devices. Repeat during reconnect and another member's removal. | Independent changes survive. Real conflicts retain both inputs for review. No unrelated interruption, wrong-target save or invented attribution. |
| E03 | Leave, remove, trash, restore, reset sync and delete a disposable account. Include cancellation, locked state and a lost passphrase. | Each operation follows existing authorization and recovery rules. Effects on other people and retained copies are explained before irreversible action. No unexplained dead end. |
| E04 | Attempt to open an unreadable shared version. Compare owner restore, guest guidance and personal recovery. Switch source while confirming. | Possible loss for everyone is clear. Only the authorized owner can restore. Revalidate source before action. Private recovery never publishes. |
| F01 | Upgrade in place from `6353eee2`, `58125b25` and `66b8fa5c` with unsent work. Include a reinstalled device and a stale installation. | Preserve identity, queued work, old drafts, receipts and privacy. Compatible private budgets keep syncing. No reset or forced conversion. |
| F02 | Run old and new hosts against compatible service responses missing optional fields. Rehearse admission pause, offline rollback and restart. | Existing members can still reach supported management and recovery. Unknown status never elevates access. Old invitation messages still work when valid. |
| F03 | Try Arabic RTL, long translated strings, maximum text size, VoiceOver, TalkBack, keyboard-only, high contrast, reduced motion and hidden values mode. | Legible roles, full addresses, reachable actions, meaningful focus after changes, no reliance on color and no disclosure through accessibility labels. |

## Coverage required for C02

Use the checked-in [action inventory](stage-7-actions.md) keyed by operation and surface. For each row, record owner, editor, viewer, private, locked, waiting, transitioning and removed outcomes. Include editor-to-viewer changes while a form is open. Compare actual service policy, control visibility, dispatch and resulting records. Do not grant broad writes to make a test pass.

| Surface | Actions to exercise |
| --- | --- |
| Transactions and accounts | Add, edit, split, duplicate, transfer, clear, approve, delete, bulk select, reconcile, account creation, archive and scheduled transactions |
| Budget and planning | Allocation, move money, goals, categories, payees, rules, Plan Ahead, loans, investments, savings and term deposits |
| Imports and personal data | Bank linking, file and text imports, matching, duplicates, assistant suggestions and notes. Verify the shared transaction and the separate personal inputs on both sides. |
| Reports and settings | Read, filters, saved views, export, printing where supported, display preferences, budget settings, backup, restore and fresh start |
| Indirect paths | Undo, redo, keyboard shortcuts, swipe and context menus, accessibility actions, app shortcuts, widgets, background work, deep links and multiple windows |
| Membership | Share, invite, re-show, withdraw, accept, decline, change role, leave, remove, transfer, cancel and shared restore |

## Evidence needed for a release recommendation

1. **Automate state changes.** Use Rust contract and persistence tests, [local multi-instance scenarios](../../../web/scripts/sync-v2-instances.mjs), desktop component tests and native tests. Vary the order of access deltas, library reads, membership responses and editor disposal. Include disconnect, duplicate responses and a missed notification followed by foreground refresh.
2. **Walk through the real UI.** Capture equivalent screens before and after. Verify pointer hit areas on Mac and actual taps, scrolling, folding and foreground transitions on phones. Obtain camera and system handoff evidence locally where supported. Keep external delivery and store entitlements explicitly unverified until separately tested.
3. **Measure responsiveness.** Compare the same hardware, fixture, language, build profile and thermal conditions on the baseline and candidate. Use small and 50k-transaction budgets. After warm-up, collect at least 30 repetitions per timed path. Record median and p95 for switcher, tab switch, month swipe, local save and settled render, plus dropped frames, peak memory and ledger reads. Separate event receipt to UI update from time waiting for network or owner. Investigate reproducible regressions above 10% and retain [existing performance gates](stage-4.md). A blocked write must disappear at invalidation even when the full refresh is slow.
4. **Check comprehension.** Run a formative pilot with at least three pairs of people unfamiliar with sharing. Rotate owner, viewer and editor. Give goals without menu names. Ask them to share the correct budget, join for free, locate their own plan, explain who sees a memo, recover a draft, find an offline purchase and predict what transfer will do. Record wrong turns, time, assistance, abandonment and incorrect beliefs. Require unassisted completion of the critical journeys and correct answers about access, payment and recovery. Redesign and retest any failure with fresh participants. This small pilot cannot establish population-wide success rates.
5. **Record the decision.** For each case save the revision, host, OS, role, fixture, steps, expected and actual states on both sides, ledger comparison, redacted evidence and pass, fail or untested. No unresolved data loss, unauthorized disclosure or action, duplicate save, misleading ownership outcome or inaccessible work. A missing platform run stays open. This UX pass cannot replace the independent upgrade, endurance and rollout gates.
