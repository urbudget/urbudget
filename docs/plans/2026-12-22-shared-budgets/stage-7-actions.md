# Stage 7 · Access by action

This is the test inventory for [C02](stage-7-qualification.md). It describes the intended control state. The [run record](stage-7-results.md) identifies the checks actually completed. A cell in this table is not a platform pass.

Read a row against the target budget's local library ID. For an open editor use its opening identity. A signed-in person can own one budget and view another. Guest access never applies to the entire account. Run the applicable actions on desktop, Android and iOS, including secondary windows, Fold resize and iPad split view.

| Action and surface | Owner | Editor | Viewer | Private | Locked | Waiting for access | Role changing | Removed |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Open, search register, inspect reports, filter or scroll | Read | Read | Read | Read | Unlock | Status | Read while authorized | Close |
| Change local display preferences, amount privacy or report filters | Local | Local | Local | Local | Local UI only | Local UI only | Local UI only | Local UI only |
| Create or open a different personal budget in the switcher | Yes | Yes | Yes | Yes | Check target | Check target | Check target | Check target |
| Create, edit, split, transfer, duplicate or delete a transaction | Write | Write | Explain | Write | Unlock | Wait | Recheck | Block |
| Clear, approve, bulk edit, reconcile, enter or skip schedules | Write | Write | Explain | Write | Unlock | Wait | Recheck | Block |
| Create or archive accounts, change loans, investments, savings or deposits | Write | Write | Explain | Write | Unlock | Wait | Recheck | Block |
| Assign or move money, change goals, categories, payees, rules or Plan Ahead | Write | Write | Explain | Write | Unlock | Wait | Recheck | Block |
| Accept an assistant suggestion affecting the shared ledger | Review | Review | Explain | Review | Unlock | Wait | Recheck | Block |
| Banks and imports, including matching, file, text and duplicate handling | Check method | Check method | No write | Check method | Unlock | Wait | Recheck | Block |
| Connect a bank, export, back up, restore or fresh start | Manage | Explain | Explain | Manage | Unlock | Wait | Recheck | Block |
| Undo, redo, keyboard action, swipe, context menu or accessibility write | Write | Write | Explain | Write | Unlock | Wait | Recheck | Block |
| Widget, shortcut, background change or deep link targeting the ledger | Recheck | Recheck | No write | Recheck | Unlock | Wait | Recheck | Block |
| Prepare a budget to share, invite, re-show, withdraw, change roles or remove | Panel | Explain | Explain | Check eligibility | Unlock | Panel | Recheck | Block |
| Accept or decline a specific invitation | Preview | Preview | Preview | Preview | Setup | Check status | Recheck | New grant only |
| Offer or cancel a transfer, consent or leave | Panel | Panel | Panel | N/A | Unlock | Panel | Recheck | Block |
| Recover a protected local copy or resume a draft in that copy | Local proof | Local proof | Local proof | Local proof | Unlock | Local proof | Local proof | Local proof |

**How to evaluate an action**

- **Write** requires a readable, writable target at entry and dispatch. Replay with an older revision, a queued action and a change in role before Save. Verify the owner's ledger and a second reader. Retain an interrupted draft when the active editor must close.
- **Explain** means hide a shortcut where appropriate or state what access is needed at the expected control. Inspection, search and selecting a different budget remain usable. An engine rejection alone fails the entry-point check.
- **Recheck** means use the latest access for this identity and the captured grant or revision. An offline save already allowed by the last confirmed role follows ordinary offline recovery. A missing response never proves delivery or a new permission.
- **Panel** and **Check eligibility** depend on the signed-in account, server capability, admission state and the action returned by the sharing panel. Keep management for existing shares available when allowed. A transfer can require a plan and a later owner sync.
- **Check method** distinguishes private connection data from a ledger change. Exercise each engine method and each supported import type. A write-capable role alone does not authorize bank connections, backup, export or shared restoration. Check printed reports, exported files and saved views separately.
- **Local proof** requires a retained incident or a published private copy on this device. A copy can contain a completed offline transaction, an unfinished draft, or both. Never recreate a transaction from a completed save. Never apply a private draft to the shared original.
