# Opus 5.5 implementation assignments

**[Start with the full Opus 5.5 prompt](../../archive/2026-12-17-implementation/2026-12-17-opus-5.5-implementation-prompt.md)**. It includes the UI consistency requirements, independent visual review and Gemini handoff.

**One release for desktop, iOS and Android** · [Reviewed base a58384e](https://github.com/urbudget/urbudget/commit/a58384ea18d2890a3affdd163f9c05a51cbc34af) · [Product specification](2026-12-17-urbudget-implementation-plan.md) · [Decision record](review-decisions.md) · [Loan storage contract](loan-records.md)

**Opus 5.5 leads eleven engineering assignments. [Gemini owns the final English review and all translations](gemini-localization.md).** 03a covers saved lines and entry. 03b covers the rules and operations that use those lines. The lead consolidates the draft English inventories, hands the completed candidate to Gemini, then verifies the localized build with the engineering owners.

## Assignment board

The dependency column lists contracts needed to integrate a feature. A contract is a small compiling interface with fixtures that can ship to another owner before the entire producing brief is complete. Use the handoff order below to avoid circular waits. All screen builders also use 10's early masking helpers.

| Assignment | Needs for integration | Primary checks |
| --- | --- | ---: |
| [01 · Storage, sync and reconciled entries](../../archive/2026-12-17-implementation/01-storage-sync-and-protection.md) | Baseline, then 05 day type for approval keys | 16 |
| [02 · Accounts and payment sources](../../archive/2026-12-17-implementation/02-accounts.md) | 01 guard, 05 source-removal preview | 8 |
| [03a · Subcategories, split identity and entry](../../archive/2026-12-17-implementation/03-transaction-entry.md) | 01 guard, 02 eligibility, 05 remap, then 03b provenance | 10 |
| [03b · Payee rules, refunds, reimbursements and conversion](../../archive/2026-12-17-implementation/03b-rules-and-reimbursements.md) | 01 guard, 03a pair, 05 loan impact, 07 target | 10 |
| [04 · Bank files, SimpleFIN and Android messages](../../archive/2026-12-17-implementation/04-imports.md) | 01 guard, 03a picker, 03b evidence, 05 coverage | 6 |
| [05 · Scheduled bills and loan posting](../../archive/2026-12-17-implementation/05-occurrences-and-posting.md) | 01 edit contract, 02 membership predicates | 10 |
| [06 · Loan planning and repayment screens](../../archive/2026-12-17-implementation/06-payoff-experience.md) | 01 guard, 02 eligibility, 05 quotes, 07 funding | 2 |
| [07 · Funding, Quick assign and Forecast](../../archive/2026-12-17-implementation/07-funding-and-forecast.md) | 01 edit and F11 storage, 02 accounts, 05 day and occurrences | 9 |
| [08 · Reports, saved views and read tools](../../archive/2026-12-17-implementation/08-reports-and-views.md) | 01 access, 02 scope, 03a pairs, 05 quotes, 07 Forecast, 10 helpers | 12 |
| [09 · Widgets and weekly reminders](../../archive/2026-12-17-implementation/09-widgets-and-reminders.md) | 03a pair, 03b rule, 05 occurrences, 07 funding. Start F18 independently | 7 |
| [10 · Amount privacy and accessible reveal](../../archive/2026-12-17-implementation/10-privacy.md) | Baseline for helpers. All integrated surfaces and Gemini delivery for audit | 2 |
| [Gemini · English and localization](gemini-localization.md) | Complete combined diff and all engineering text inventories | Release gate |

Each engineering brief lists its primary checks. Together they cover 36 subcategory, 6 account, 12 loan and 23 cross-feature scenarios, plus 8 bug IDs and 7 settings. The primary owner assembles evidence for that case across the relevant surfaces. Other contributors run it where their work intersects. The [master plan](2026-12-17-urbudget-implementation-plan.md#scope) defines behavior. The [persisted contract](loan-records.md) defines wire shapes. This board governs assignment and integration.

## Suggested execution with four engineering agents

| Stage | Agent A | Agent B | Agent C | Agent D |
| --- | --- | --- | --- | --- |
| 1. Baseline | 01 edit envelope, storage and test builds | 02 eligibility and order fixtures | 10 shared reveal and mask API on all platforms | 05 day type, leg identity and coverage fixtures |
| 2. Independent work | 01 sync choices, F05 and day-aware keys | 09 F18 and legacy snapshot decoding, then 02 lifecycle | 03a definitions, split resolver and B01/B04 | 05 occurrence calculation, remap and import contracts |
| 3. Domain implementations | 03b rules, refund evidence and reimbursement | 07 funding and Forecast API, then F08 and F11 | 03a editors and SMS picker, then 04 candidate tests | 05 posting and payoff math, then 06 isolated screens |
| 4. Integrate consumers | 03b conversion and 01 combined writer checks | 07 projections and 09 complete widget UI | 04 imports, 08 register and report integration | 06 planner entry points and 08 read tools through its integrator |
| 5. Integrated candidate | Mixed-client rehearsals | Verify funded amounts and widget transitions | Recheck saved views and imports | Verify plan and schedule commands on all clients |

Start 06 against the published 07 funding result. Wire 08 Forecast after 07 supplies its calculations. Publish 03b rule evidence first so 04 can proceed while 03b finishes conversion. Finish all 09 widgets in stage 4. Stage numbers describe staffing. Apply the six product checkpoints below in order on the combined branch.

**Final sequence.** The lead freezes the candidate and reconciles the combined text inventory. A Gemini model reviews English, fixes copy and owns all target-language updates. The lead verifies the resulting catalogs and rebuilds every surface. Run cross-client QA on those builds. Owner 10 runs the final privacy audit last, including translated disclosures, assistant output and widgets. Any subsequent copy change returns to Gemini and reopens the affected checks.

## First handoffs

1. **Lead.** Confirm the reviewed commit or a newer reconciled descendant, protect unrelated files, follow the [Requests process](2026-12-17-urbudget-implementation-plan.md#build) and capture the section 12 baseline. Use disposable data. Collect one [inventory](gemini-localization.md#inventory) per brief, including an explicit empty result when no user-visible copy changed.
2. **01, 02, 05 and 10 publish first.** 01 publishes typed edit, impact, errors and approval inputs. 02 publishes eligibility before lifecycle work. 05 publishes `CalculationContext { viewMonth, asOfMonth, asOfDate }` and the source-removal and remap callbacks. 10 publishes safe display helpers before screens land. 05 can then consume 02's predicates and 01's guard. 02 completes lifecycle with the 05 callback. Neither waits for the other's finished UI.
3. **One day context.** 05 defines and validates the type once. 07 wires it through `calculate_at`, ranges, Forecast and Quick assign. 01 threads it through service and cache contracts, consent fingerprints and stale-result rejection. The same actual calendar date must reach all clients.
4. **03a, 03b and 04.** 03a publishes the resolver before needing 03b’s provenance. 03a gives 03b the parent/child resolver and 04 the Android `TransactionDialog.extraFields` picker for untouched, parent-only and explicit child choice. 03b supplies the winning rule, saved-default provenance, merchant evidence and refund agreement to 04. 04 returns eligibility changes, stale-selection fallback and evidence fixtures to both. 03a gives 08 the A4 fixture, saved transaction ID, revision-scoped line key and a selector for all lines under a parent, plain lines only or one specific child.
5. **04 and 05.** Pass original bank wording, saved owner and stable leg, match revision, schedule and due date. Exercise an SMS duplicate, both partial-payment cases, an imported charge and pooled candidates. 01 checks the entire resulting edit.
6. **05 and 07.** Publish the amount and due-date breakdown from X13 and X14. 07 supplies the effective target, reservations, projected impact and funding evidence to 03b, 06, 08 and 09. This handoff cannot depend on completed screens.
7. **Feature owners and Gemini.** Feature owners submit draft English keys, contextual examples and accessibility notes. The lead integrates English source resources, merges the inventory and resolves source conflicts. Gemini is the sole editor of final English and translated catalogs at the end.

## Shared-file ownership

Use independent branches or isolated checkouts for overlapping changes. Keep one integrator for each shared file on the combined branch. Submit a focused helper, tested call-site change or narrow patch to that integrator. Rebase against the last integrated contract before touching a shared hunk.

| Shared area | Integrator | How others contribute |
| --- | --- | --- |
| `domain.rs`, `store.rs`, `patch.rs`, `commands.rs`, `runtime.rs`, Tauri registration, shared client models and patch decoders | 01 | Domain owners provide typed functions, validation callbacks, fixtures and required route registration. 01 reviews the complete dispatch order. |
| `sync_merge.rs`, cloud services, `fresh_start.rs`, `import_sync.rs` and conflict viewers | 01 | 02 supplies type preservation. 03a supplies child resolution. 05 supplies period and membership checks. 07 supplies treatment eligibility. |
| `ynab.rs` and `ynab_files.rs` | 01 | 02 provides imported account types, 05 provides the charge classifier, 08 verifies export invariants. |
| `ledger.rs` | 05 | Coordinate 01's protected postings, 03a’s split mutation and 08’s original ordinal and saved references. |
| `workflows.rs` | 03a | Integrate 02's lifecycle, 03b’s rules and conversion, and 07's Underfunded changes as isolated functions. |
| `reimburse.rs`, reimbursement UI, rule settings and conversion | 03b | Use the 03a resolver and 01's guarded preview. Pass refund helpers to 04. |
| `schedules.rs`, `loans.rs` and new loan math modules | 05 | 03a handles templates and leg retention through helpers. 04 invokes matching. 07 and 09 consume immutable occurrences. |
| `engine.rs`, `targets.rs`, `ahead.rs`, `BudgetPage.tsx`, `BudgetInspector.tsx`, `TargetEditor.tsx`, `TargetFields.tsx`, `CategorySheet.swift`, `BudgetSheets.kt` and Budget funding UI | 07 | Accept child management panels from 03a and 03b and the plan entry action from 06. Keep one resolver for effective funding. |
| `reports.rs`, `ReportMath.kt`, `ReportModels.swift`, `Reports.tsx`, `TransactionsList.swift` and report navigation | 08 | Merge sections for 02 filters, 07 Forecast, 06 loan links and 10 privacy separately. Preserve #112 and #113. |
| `forms.tsx`, `TransactionRow.tsx`, `Register.tsx`, `TransactionsScreen.kt`, `TransactionEditor.swift`, `ScheduleEditor.swift` | 03a | 02 contributes account rules, 04 contributes review choices, 05 supplies exception previews and 08 supplies query/view controls. |
| Account and card screens, setup and `SetupWalkthrough.tsx` | 02 | 03b contributes replacement, 06 supplies planner routes, 01 supplies protection hooks. |
| Loan payment and payoff plan components | 06 | Accept 05 typed commands and 07 funding results. Preserve one atomic save. |
| `bank_import.rs`, `sms_import.rs`, `assistant/sms.rs`, SimpleFIN, IBKR and import reviews | 04 | 03b supplies explicit pair rules. 05 supplies schedule and loan evidence checks. 08 supplies negative tests for the SMS-only tool restrictions. |
| `assistant/proposals.rs` | 01 | 03a and 03b supply pair, rule and mutation safety. 05 adds loan and occurrence checks. Keep preview and commit consistent. |
| `assistant/tools.rs`, `dispatch.rs`, `mcp.rs`, `prompt.rs` and `workbook.rs` in the assistant module | 08 | Integrate 05's projection and 10's disclosure policy. Keep tool names, schemas and machine identifiers independent of copy edits. |
| Widget and reminder files | 09 | 03a and 03b supply the quick-entry resolver. 05 and 07 provide due facts and allocations. |
| Privacy helpers and screenshot tests | 10 | Keep lifecycle policy centralized. Other owners update their own display surfaces. |
| Top-level app shells, settings pages, English resource integration, guide sources, fixture index and CI | Lead | Reconcile draft English keys, comments and generated-source inputs once. Do not distribute translation edits across branches. |
| Final English and all affected localization catalogs, glossary and localized text | Gemini | After feature integration Gemini revises English in place, then translates. The lead verifies builds, regenerated guides and evidence. |

## Merge and delivery gates

Follow the [six checkpoints](2026-12-17-urbudget-implementation-plan.md#build) in one integration branch. Passing one checkpoint does not authorize a separate release.

- **Baseline.** Capture reproducible current failures and unchanged examples. Include all current platform build tags.
- **Safe persistence.** Integrate readers, domain validators, supported writes, upgrade and backup behavior, inverse history and old-writer protections before real first use. Revisit after adding all commands. No feature branch may advertise partial budget schema 3 support.
- **Entry.** Exercise account setup, budget-boundary transfers, corrected suggestions, split edits, explicit rules, weak imports, SMS review, refunds and reimbursement in the actual editors.
- **Funding.** Reconcile charge coverage, reminders, projected cash, funded amounts and overdues against the same dated fixtures. Verify independent approval of any shared loan set. Check repeated import, restart and sync.
- **Every client.** Complete UI, accessibility, privacy, help and performance work with draft English. Hand the entire release diff to [Gemini](gemini-localization.md) for English review and all 13 translations before checkpoint 6.
- **Release evidence.** Use the [verification commands](2026-12-17-urbudget-implementation-plan.md#verification) and [cross-feature cases](2026-12-17-urbudget-implementation-plan.md#s11-3). Aggregate all primary checks with commit, host, command and actual outcome. Mark any unsupported or unrun case explicitly. Verify store readiness and the optional first-use warning. Do not change live sync flags, production data or publish builds as part of implementation testing.

## Prompt for the implementation lead

> Implement the UrBudget release from this board and the linked specification on a current descendant of a58384e. Start with the baseline and contract handoffs. Use the numbered assignments and single file integrators. Keep Rust authoritative for transactions, approvals, eligibility and amounts. Integrate in dependency order. Each engineering assignment writes draft English and supplies the text inventory. After feature integration, hand the entire candidate to a Gemini model for final English review followed by localization. Verify its changes on the combined build and finish with the privacy audit. Deliver one complete release candidate and a traceable test report. Keep unrelated working changes intact and leave publication to the release owner.
