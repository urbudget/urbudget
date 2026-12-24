# Stage 7 · Sharing that fits everyday budgeting

**Implementation plan for desktop, Android and iOS** · Proposed 24 December 2026 · [Evidence and findings](stage-7-review.md) · [Qualification matrix](stage-7-qualification.md)

**Implementation update** · [Combined local checks and remaining work](stage-7-results.md) · [Actions by role](stage-7-actions.md)

**Start with a single working journey across all three apps.** An owner changes a viewer to editor. The person starts a transaction. The owner switches them back to viewer. The person can see the budget, understand the change and finish the draft privately. Repeat after an offline save and a restart. This exercises the riskiest parts of the design before investing in new screens.

Public sharing, admissions and file conversion stay disabled. Use isolated local fixtures for development. This plan starts from the tested `66b8fa5c` changes, including the personal-budget fix. Reconcile any intervening work before the first change. Keep the existing sync protocol, trust checks, installed budget format and [release sequence](stage-6.md).

## What success looks like

| Task | Target experience | Proposed acceptance measure |
| --- | --- | --- |
| Share the open budget | Tap the budget name, then Share budget or People & permissions. The budget is already selected. | At most two actions to reach the relevant screen from an open budget. No second budget picker. |
| Join without an existing budget | Choose Join with invitation, confirm the sender and role, complete any required setup and open when ready. | A visible starting action on the welcome screen. No purchase required for an eligible invited guest. No re-entry of a successfully accepted invitation. |
| Switch between shared and personal work | Choose the budget by name and role. New budget is always available in the switcher. | Opening one's own budget never depends on another budget's permissions. The previous month, filters and scroll position survive where valid. |
| Enter a purchase | An editor knows where the purchase will go. A viewer can inspect entries and learn how to request edit access. | Zero known-denied data-entry flows. The budget appears in the editor before Save. No extra confirmation on an ordinary purchase. |
| Lose access | See what changed, where saved work went and whether another person will see it. | One visible action from the notice to the relevant recovery item, including after relaunch. No hidden gesture. No duplicate posting. |
| Continue working | Background sync quietly updates the affected rows. | No tab reset, focus jump, repeated notice or blank screen for a routine change. No network wait on normal tab navigation. |

These are design targets. The earlier walkthrough establishes the failure cases. It did not measure these targets.

## The proposed experience

### One place to choose a budget

Use the existing switcher on desktop and the budget title or library entry on mobile. Keep direct access through Account & sync. All routes open the same destination for a specific budget. Preserve native navigation, Back, keyboard focus and the user's last place. On a wide Fold or iPad, show list and detail when space allows. On resize, keep the same selected item, typed text and confirmation.

| Example switcher | Secondary text | Primary action |
| --- | --- | --- |
| **Needs attention** · Unfinished purchase | Saved privately on this device | Review draft |
| **My budgets** · Household | Shared by you | People & permissions |
| **My budgets** · Personal | On this device | Open |
| **Shared with me** · Family | Editor · Changes waiting to sync | Open |
| **Shared with me** · Travel | Viewer | Open |
| **Shared with me** · Invitation from Sam | Waiting for the owner to sync | View status |
| **New budget** · **Join with invitation** | Independent of the open budget's role | Create or join |

Use the real sender address only where already authorized. The names above are illustrative. Give each budget one row. A task in Needs attention links to its subject and disappears when resolved. Hide empty groups. Preserve custom ordering within each group. Keep Trash separate. Show a neutral locked row where names or values are unavailable. Distinguish ownership, where data lives and whether changes have reached sync. Avoid calling a single-user synced budget shared.

### From the owner to the recipient

1. **Choose who can see what.** Show the budget title, history included, full sign-in address, role and a short privacy explanation. Default to Viewer. For example, “Members can see past transactions, memos and account notes. Your bank connection and private assistant notes stay with you.” Show required updates or sync setup before promotion. Explain that preparing the budget alone gives nobody access. If the person cancels later, describe the actual resulting state.
2. **Hand off privately.** Say “Send this invitation to Alex yourself. UrBudget won't email it.” Offer the supported private handoff, QR and copy paths. Show expiry, pending status, Show invitation when available and Withdraw. Dismissing the share sheet leaves it pending. Never say Delivered or Read on that basis. A duplicate routes to the existing invitation. A self-invite explains how to sign in on another device.
3. **Preview before joining.** Accept a whole message or link. Show the signed-in account, verified sender, role, readable permissions and who can see the recipient address. Provide Join, Decline and Back. Keep Decline distinct from closing the preview. For two invitations from one sender, evaluate a matching, non-secret reference from information already available at both ends. Never display a token fragment or upload a name. If unavailable, explain that the name appears after access is granted and ask the user to confirm privately before joining.
4. **Continue through setup.** A guest sees “You can join this budget for free” when eligible. The [initial claim](../../../web/src/sync-v2/resources.ts) can succeed while [the app still needs sync setup](../../../crates/urbudget-services/src/cloud/v2/sharing/house.rs). At that point say “Finish setting up sync to join.” Keep the invitation in memory through setup, revalidating the intended account. Clear on lock, account change, cancellation or exit. Preserve recovery-code acknowledgement. After a restart, check membership first. If still unaccepted, let the same person reopen the original valid message. If accepted, continue without the message. An unknown outcome while offline calls for reconnecting before retry.
5. **Wait with a reason.** When the owner must act, say “You've joined. The budget will open once the owner opens UrBudget and syncs.” Distinguish this from being offline, needing to unlock or needing an update. Give the owner a corresponding prompt if action is required. Replace the waiting row in place with Open. Never switch away from another budget or editor when access arrives.

### Work together without interruptions

- **Viewer** can inspect transactions, explore reports, search and change viewing filters. Explain “You can view this budget. Ask the owner to make you an editor.” Keep the explanation available from My access. Omit unavailable write shortcuts. Give an explanation where people expect a control. Do not add an inbox for requesting access.
- **Editor** can enter eligible shared changes. Keep budget identity visible in transaction, import and bulk flows. Label private inputs where confusion matters. Explain when a bank import will add shared transactions. Keep management, export and backup options consistent with the specific operation's engine policy.
- **Owner** can reach invitations, roles, removals and transfers directly. Show full target identity at confirmation. Explain that removal takes effect as devices reconnect and cannot recall existing copies. Preserve an easy Cancel path.
- **All roles** see the last confirmed state. Show “Saved on this device” for a local commit awaiting delivery and “Synced” only after confirmation. If someone else's change touches the same field during editing, keep the user's draft and open existing edit review. Show the current value and the proposed change. Recheck the target before committing. Keep unrelated updates quiet.

### When access changes

| Event | Destination and wording | Safeguard |
| --- | --- | --- |
| Viewer becomes editor | Stay in place. “You can now edit this budget.” | Refresh role and actions together. Preserve the current page. |
| Editor becomes viewer | Keep the same readable budget open. “You now have view-only access. Your unfinished purchase is saved on this device.” Offer Review draft only when verified. | If access is temporarily unreadable, show Updating access until resolved. Never claim work is saved before confirmation. |
| Removal, leave or completed handover | If affected, return to the library with a specific outcome and Review saved work if available. Otherwise keep the active budget open. | Clear inaccessible content, cached previews and open sheets immediately on confirmed loss. Show the reason only when known. |
| Transfer offered | Explain who pays and that the former owner loses access. Show Accept only when offered by the service. Otherwise show the exact prerequisite and next action. | Preserve Cancel while available. Distinguish plan eligibility, an unreadable device and a transfer already completing. Recheck when returning from setup. |
| Work recovered | “This copy is only on this device. Other members won't see changes here.” Offer Open copy or Resume draft. | Never silently switch to the shared original, upload the copy or add an already saved entry again. |

## Implementation order

Work in reviewable changes that include the engine contract, all affected hosts and tests for each journey. The first end-to-end milestone is **7A plus 7B**. Run its device checks before expanding scope. The minimum release scope runs through 7F.

### 7A · Give every screen the same view of access

**Depends on** the tested candidate and isolated QA fixtures. **Exit** when the same budget has one consistent role across every surface, including a role-only refresh.

1. Reproduce the stale Mac badge and both mobile demotions with local event traces. Record relative ordering of snapshot reads, access invalidation, editor checkpoints, navigation and dismissal. Use synthetic labels and timings only. Exclude values, paths, addresses and invitation contents.
2. Use Rust's library snapshot for local access, active ID and availability. Retain the existing sharing panel for relationship state and permitted membership commands. Add structured reason and next-step fields where a host currently has to interpret a sentence. Supply localized fallback text. Keep command validation in Rust and the service.
3. Publish one observable budget state per host session. Key local entries by session and catalog ID. Link a pending relationship to the eventual entry using its verified account and resource identity through the engine. Keep grant and roster versions on management actions. Distinguish confirmed local/private entries, loading, locked, waiting, readable, removed and recovery. Missing data on an unresolved shared entry cannot grant writes.
4. On access invalidation, block affected stale actions synchronously. Refresh affected entries even if no financial revision changed. Ignore completions from earlier account sessions, active selections or requests. Refresh applicable management details on open, reconnect, foreground and membership change. Never wait for the roster network request to render the register. Use the existing offline policy until an actual change is known.
5. Add a shared set of fixture inputs and expected actions. Start with viewing, transaction creation, clearing, export and personal New budget. Apply the same eligibility check before opening and again on dispatch. Keep the engine rejection path for races. Translate any rejection to a specific next step.

### 7B · Keep the user's place and recover work

**Depends on** 7A. **Exit** when both interrupted purchase scenarios pass through restart on each host, including retry and a second incident for the same budget.

- Centralize routing after access changes, at startup and when returning from background. Wait for a settled library before deciding that setup is needed. Prioritize account locks, then a valid active selection, then a library with relevant next actions. Use first-run setup only when there is genuinely no prior state or pending task.
- Capture immutable budget and editor identity at editor creation. Serialize updates, save outcomes and teardown. A forced dismissal must preserve the last durable checkpoint. Reserve discard for confirmed cancellation or proven successful completion. Test failures between last input and persistence. If preservation fails, keep the draft available where authorized and explain the failure.
- Build a **Saved work** view over existing recovery records and receipts. Separate protected copies, active editor drafts, unsaved write recovery and the owner's restore-for-everyone command. A local draft can never lead to restoring the shared ledger. Use a stable incident identifier and the returned destination ID. Repeated taps or a restart must open the original result. Distinguish real separate copies with a reliable time or unique local label. Reveal source details and counts only when authorized and available. Do not decrypt every copy to populate the list.
- For a **saved offline purchase**, lead to the copy's existing transaction or register. For an **unfinished purchase**, offer a readable summary and Resume into an appropriate writable private copy after access loss. Restore typed fields, validate account and category references, and require explicit Save. Compare the baseline for modifications. Missing references require review. Never bind by name or the currently selected budget.
- Inventory every checkpoint producer before implementing new capture fields. Add a small versioned description for new financial forms only if needed. Read known legacy shapes. Offer a labelled, privacy-aware review for unsupported fields and keep the source intact. An unreadable future version gets an update path. No raw JSON. No automatic discard.
- Prove the boundary between transaction commit and checkpoint cleanup. Prefer one durable local transaction for a completed draft and its receipt. Otherwise require a durable association and reconciliation before allowing another submit. An ambiguous commit must lead to review. Test crash and retry at both boundaries. Use existing receipts for copy creation separately.

### 7C · Cover all actions and make switching predictable

**Depends on** 7A and the routing rules in 7B. **Exit** when the action inventory in the [qualification matrix](stage-7-qualification.md) passes.

Introduce the grouped switcher and contextual sharing routes. Keep personal creation and switching independent of current membership. Separate reading a report, changing a local display preference, changing shared financial data and managing a budget. Map actual engine authorization for each action. Include menus, accessibility actions, shortcuts, widgets, import queues, batch edits and already-open dialogs. Preserve tab state by budget and account. Purge inaccessible caches and reject stale callbacks after switch or sign-out.

### 7D · Close the invitation loop

**Depends on** 7A and 7C. **Exit** when a first-time guest joins without guidance and the owner can resolve pending, duplicate and interrupted invitations.

Implement the owner and recipient journey above. Reuse a single preview and confirmation route for supported entry points. Keep setup continuation in memory until acceptance. Update the invitation message instructions to match the new routes while retaining the original paste route. Map known owner errors locally or through typed service reasons. Keep wrong-recipient errors private. Handle expired, withdrawn, declined, reused, paused and temporarily unreachable cases. Run the two-invitations test before choosing a matching reference. Avoid introducing a new invitation format in this stage.

| Milestone | Owner sees | Guest sees |
| --- | --- | --- |
| Invitation created or shared | Invited, expiry and allowed actions | The private message, if delivered |
| Previewed or claimed during setup | Invited, with no read receipt | Review invitation or Finish setup |
| Accepted, awaiting owner sync | Joining and any required owner action | Waiting for owner, with a way to leave |
| Owner published, guest still downloading | Current membership | Downloading or the actual connection problem |
| Locally readable | Current membership | Budget name, role and Open |

Only show a milestone when the service or local engine can confirm it. A guest does not need to understand these internal steps.

### 7E · Resolve ownership, access and sync interruptions

**Depends on** 7B–7D. **Exit** when both sides of a transfer can tell who owns the budget and who needs to act next after interruption.

Represent pending offers, eligibility blockers, consent and completion separately. Refresh entitlement and readability on return. Keep existing management and safe exits available during admission pauses where authorized. Validate the displayed recipient and grant again at confirmation. Add clear outcomes after leave, removal, transfer, loss of sponsorship, update requirements, trash and reset. Keep data-loss warnings for shared restoration separate. Add the quiet status and edit-review behavior described above. Suppress unrelated prompts, including rating requests triggered solely by received edits, imports or recovery.

### 7F · Qualify and decide

**Depends on** 7A–7E. Freeze one local candidate. Run the [qualification matrix](stage-7-qualification.md), [existing upgrade and crash checks](testing.md) and the [Stage 6.9 recovery checks](stage-6.9.md). Record failures, untested combinations and before/after screenshots side by side. Require a separate rollout decision after the evidence is reviewed.

## Where to make the changes

| Layer | Starting points | Responsibility |
| --- | --- | --- |
| Shared Rust services | [Library](../../../crates/urbudget-services/src/library_api.rs), [notifications](../../../crates/urbudget-services/src/cloud/notifications.rs), [panel](../../../crates/urbudget-services/src/cloud/v2/sharing/panel.rs), [membership](../../../crates/urbudget-services/src/cloud/v2/sharing/house.rs) | Supply coherent local access, reasons and valid actions. Retain exact grant and roster validation. Keep expensive detail reads off the navigation path. |
| Persistence | [Sync storage](../../../crates/urbudget-core/src/sync_storage.rs), [withdrawal](../../../crates/urbudget-services/src/cloud/v2/withdrawal.rs), [recovery](../../../crates/urbudget-core/src/budgets/recovery.rs) | Verify incident identity, receipt reuse, editor lifecycle and safe retry. Reuse existing storage first. |
| Desktop | [Cloud](../../../desktop/src/cloud.ts), [sidebar](../../../desktop/src/Sidebar.tsx), [household](../../../desktop/src/Household.tsx), [budget dialogs](../../../desktop/src/BudgetDialogs.tsx), [editor checkpoints](../../../desktop/src/editorCheckpoint.ts) | Remove independent role caching. Cover secondary windows, application commands, keyboard access and native dialogs. |
| Android | [Invalidation](../../../android/app/src/main/java/app/urbudget/nativeapp/SyncInvalidation.kt), [view model](../../../android/app/src/main/java/app/urbudget/nativeapp/BudgetViewModel.kt), [sharing](../../../android/app/src/main/java/app/urbudget/nativeapp/ui/SharedBudgets.kt), [library](../../../android/app/src/main/java/app/urbudget/nativeapp/ui/LibraryScreen.kt), [editor drafts](../../../android/app/src/main/java/app/urbudget/nativeapp/ui/EditorDrafts.kt) | Apply coherent state in Compose. Preserve drafts, sheet identity, selected budget and scroll through resize, recreation and relaunch. |
| iOS and iPadOS | [Sync coordinator](../../../ios/UrBudget/Core/SyncCoordinator.swift), [sharing](../../../ios/UrBudget/Screens/Sync/SharedBudgetsView.swift), [library](../../../ios/UrBudget/Screens/Library/LibraryView.swift), [budget forms](../../../ios/UrBudget/Screens/Budget/BudgetForms.swift) | Bind editor identity before asynchronous dismissal. Coordinate sheet, scene and library navigation. Allow full text at accessibility sizes. |

## Compatibility and rollback

Keep bridge additions optional and test missing fields. Established local budgets must work offline. Unrecognized sharing states should explain that an update or refresh is needed. Do not infer sponsorship, member identity or permissions from localized strings. Reuse existing action requests, invitation links, recovery entries and receipts. If the draft safety proof needs persistence changes, require an additive, independently tested migration and interrupted-upgrade fixture before merging it. No ledger conversion or extra copy of the budget for UI state.

A rollback must retain readable recovery records, pending work and authorization checks. Disable new entry points independently of recovery and existing access management. Keep the newer compatible reader in place for already shared data. Stop admissions using the existing controls if safety or usability gates fail. Do not turn on sharing as part of this implementation.
