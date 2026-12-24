# Stage 7 · Physical device review

24 December 2026 · Local QA builds based on `1e8a02ed` and follow-up changes · [Original results](stage-7-results.md) · [Qualification matrix](stage-7-qualification.md)

**Keep public sharing and file conversion disabled.** All three roles worked on each of the three devices. The highest-risk finding was the iPhone silently moving from a shared budget to an editable private copy during demotion. The corrected build presented the library and retained the draft through another launch.

## Evidence and boundaries

The Mac ran the desktop app with a separate data directory. The walkthrough used its actual webview controls and window snapshots. The Fold used the Android accessibility tree, guarded touch input and both physical displays. The iPhone used XCUITest on an iPhone 16 Pro Max. The exercises used a local Worker with sharing enabled just for this fixture, four synthetic accounts and a synthetic USD budget. No product gate, production record or external invitation was changed. The separate monitored endurance jobs had their own builds, ports and stores.

Sign-in, initial budget seeding and checks of the local stores used the QA bridge. Owner and member actions used app UI. A local fixture supplied eligibility for the two ownership transfers to phones. Desktop-created invitations were passed locally to the phones. The mobile-created QR codes were read locally using macOS Vision and the resulting links were entered into the receiving apps.

The report folder `reports/stage7-physical` in the parent repository contains a self-contained `index.html`, original selected PNGs, `walkthrough.json` with per-capture timestamps and `checks.json` with role and ledger checks. It is intentionally outside the product commit. These are selected steps across repeated runs. Some older screens document the problems that prompted the updates. Private invitation payloads and recovery codes are excluded.

## Roles exercised

| Device | Owner | Editor | Viewer |
| --- | --- | --- | --- |
| Mac | Enabled sharing on a private budget, checked self and duplicate invitations, invited both roles, changed access, withdrew an invitation and transferred ownership | Regained controls without a budget edit, changed Seed back to uncleared, accepted the return transfer | Rejoined using the Fold owner’s invitation and opened the register with write controls unavailable |
| Fold | Accepted after declining an earlier offer, invited the Mac, promoted it and handed off to iPhone | Joined, started a draft, saved a second purchase offline, and later accepted a replacement invitation | Rejected an edit, created and reopened Personal, reviewed a handoff without a plan, canceled leaving and then left |
| iPhone | Accepted ownership, invited the Fold back, canceled then confirmed removal, transferred back to the Mac | Cleared Seed and held an unfinished purchase through a role change | Matched the invitation reference, joined without a plan, checked read-only behavior and left |

The Mac, Fold and iPhone each held the owner role for the same shared budget. Each outgoing owner lost shared access when the transfer completed. The last handoff waited while the iPhone was being updated. Ownership completed when the old owner returned. The recipient's acknowledgement alone did not complete the transfer.

## What went wrong and what changed

| Observation | Change | Evidence |
| --- | --- | --- |
| The Mac returned to first-time setup after handing off its only budget while still signed in. | The shared library response keeps signed-in users in the library when the catalog becomes empty. Signed-out first launch remains available. | Shared Rust regression test. The Mac ran the original native engine during the walkthrough. The final signed-in empty-library route still needs a Mac UI repeat. |
| After demotion, iPhone displayed a missing-budget alert. With private copies present it could open one automatically. | Drafts require a writable budget identity. Closing a form uses its resolved budget. Automatic reopening is confined to startup and skips pending recovery. | With two private copies already present, a new $0.04 draft landed in Saved work. No budget auto-opened on demotion or cold launch. Manual recovery saved it once into copy 3. |
| The Fold told people to press and hold a saved copy. Completed copies still offered to recover an edit on both phones, without explaining an empty result. | The Fold explains the tap and omits the empty currency separator. Both mobiles offer Review saved work, report an empty review and separate the recovered destination from the active shared budget. iPhone shows drafts above the list. | Updated Fold recovered work saved on the previous build. Empty review was checked on both phones. |
| Viewers could mistake the register for an editor. The wide detail pane also suggested editing. | The register shows a role-sensitive View only control on both mobile platforms. Wide layouts explain the restriction. | iPhone and Fold register, Fold inner pane and explanatory dialog. Existing service authorization remains in place. |
| The iPhone advertised a subscription requirement to a free guest. During setup, joining could dismiss the recovery code before acknowledgement. | Mobile invitation setup waits for the recovery step. The plan warning respects guest eligibility. Billing problems remain visible. | Fourth account on iPhone stayed pending on Mac while the code was visible, then joined after acknowledgement without a plan. The updated Fold first-time setup sequence still needs a fresh-account repeat. |
| Withdrawing an invitation after someone had previewed it correctly refused access but still offered Join. | A failed answer invalidates the preview and allows the invitation to be checked again. The input is retained. | Retried live on both phones, including replacement on the Fold. The desktop test verifies a fresh preview before a replacement can be accepted. |

## Safety checks and results

- The Fold rejected the message addressed to the iPhone and exposed no budget. Declining removed the pending invitation. Withdrawal with a preview open granted no access.
- The original $1.25 purchase changed clearing status in both directions across the three stores. Viewers could not change it. The owner never received the private $0.08 or $0.04 drafts.
- We isolated only the Fold’s local sync connection and verified the offline state. The saved $9.62 Food purchase was marked waiting. After the owner removed the editor, the Fold restarted, reconnected and received an app update with recovery still pending. The purchase appeared once in private copy 2, separate from copy 1. It survived another restart and unfolding. The shared register still contained only the original purchase.
- The Fold and iPhone each left a budget voluntarily. Their private library entries remained accessible. The shared membership was removed from the owner’s list.

| Automated check | Local result |
| --- | --- |
| Shared Rust services and sync library integration | 423 unit tests and 8 integration tests passed. Two large-payload qualification tests were ignored by default. |
| Android debug JVM suite | 965 passed in 107 suites. The final installed APK reused the already built native library. |
| Desktop | 92 passed in nine targeted suites. TypeScript and Vite built successfully. |
| Apple | Signed device builds and UI runs passed. Four focused Swift XCTest methods ran on the Mac against the production sync key, recovery code and plan definitions. |
| Localization | 6,021 entries consistent across the apps and 13 translations. |

These were targeted retests after each fix. The complete nine-role matrix spans several builds. The final changes did not alter storage versions or protocol formats.

## Before rollout

Repeat the full matrix on one frozen release candidate, including clean installation, a production upgrade and first-time joining with interrupted recovery-code setup. Repeat last-budget handoff on the rebuilt Mac and verify Windows and Linux host behavior separately. Include actual camera scanning, external invitation routing, expiry, paid-plan purchase and renewal, locked-device revocation, long background suspension, screen readers, large text and translated layouts. These checks were outside this physical run. Use the [full matrix](stage-7-qualification.md) for the remaining permissions and feature-level cases.

A viewer can still encounter controls that explain the restriction when tapped. An example is the cleared status circle. The service denied the attempted write. The transaction form also leaves the active budget implicit. These are remaining UX concerns for households with similarly named personal and shared budgets.
