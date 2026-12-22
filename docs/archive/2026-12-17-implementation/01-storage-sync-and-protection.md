# 01 · Storage, sync and reconciled entries

[Assignment board](../../plans/2026-12-17-implementation/README.md) · [Shared build rules](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#build) · [Acceptance matrix](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#acceptance) · [Commands](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#verification)

**Read for this assignment** — [2. Build order and shared contracts](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#build) · [5. Sync, refresh and compatibility](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#sync) · [8.2 F05 reconciled entries](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s8-2)

**Primary checks** — `F05`, `A11`, `A12`, `A15`, `A19`, `A29`, `A35`, `L08`, `L09`, `X01`, `X02`, `X03`, `X10`, `X18`, `X19`, `X23`

## Start and publish the contracts

Own the shared edit boundary, schema detection, storage transitions, patches, sync and recovery. Publish a compiling interface and small fixture for each collaborator first. Coordinate with 05 on [loan records](../../plans/2026-12-17-implementation/loan-records.md). No other assignment should create a second version policy.

1. Capture current engine and service behavior with two budgets, a queued writer, one lossless backup and an inverse patch. Publish one validation result for a proposed edit, carrying the revision, impact, upgrade reason, required approvals and stable preview key. Make the key cover the local day if the result depends on it.
2. In `domain.rs`, `store.rs`, `sync_storage.rs`, `patch.rs` and the three patch readers, preserve budget schema 2 / SQLite storage protocol 3 by default. Implement the permanent budget schema 3 / SQLite storage protocol 4 minimum. Guard open connections, proposed drafts, direct patch writes and background jobs. Verify the backup before the first upgraded commit. F11 alone never adopts. A confirmed F05 policy does.
3. Give 02–09 typed inputs and results for the combined review. In `commands.rs`, runtime adapters and Tauri entry points, keep thin route registration here and feature parsing with the domain owner. Register all loan metadata as one version with the child definition list. Keep experimental work isolated until all writers and readers are safe.
4. Implement F05 once against the expanded old and new ledger. Reuse it from imports, bulk, payments, category replacements and assistant proposals. Integrate guarded Undo on both service paths and desktop history. Simulate both an expired preview and a failed save after approval.
5. Own `sync_merge.rs`, `import_sync.rs`, cloud v1/v2 and conflict viewers. Enforce the grouped payee pair, automatic label tie-break with verified recovery, loan components and explicit member sets. Validate the accepted graph before publication. Install the preservation hooks provided by the other owners in `fresh_start.rs`. Do not open a legacy publication route for upgraded content.

## Integration dependencies

Use 05’s calculation context in cache keys, adapter inputs and approval fingerprints. Own `assistant/proposals.rs` and route domain checks through their owners. Implement exact [local and cloud outcomes](../../plans/2026-12-17-implementation/loan-records.md#merge) for X19. A later combined plan needs an independent confirmation. Preserve unknown history fields alongside `loanPeriods` across repeated Fresh Starts.

The first output is the edit and data contract. The final output is the integrated writer after fixtures from 02, 03a, 03b, 05 and 07 pass. Run service processes and mixed historical builds separately. Preserve local pending work on a rejected upgrade. Test a second independent budget throughout.

## Completion evidence

Return a case table for ordinary, first adoption, cancel, undo/redo, restore, old connection, old remote writer, unexpected version, recovery-copy failure and two offline loan links. Show the pre/post file versions, sync head and history depth. Verify F05 on a reconciled incoming split and a canceled history action. Include both a new-format refusal and a successful unchanged-budget sync.

Run the relevant section 12 checks. Report changed files, fixture results, remaining dependencies, unrun checks and defects. Implement accessibility and masking now. Supply draft English and the [text inventory for Gemini](../../plans/2026-12-17-implementation/gemini-localization.md#inventory). Gemini owns final English and all translations after integration. Leave translated catalogs to that pass.
