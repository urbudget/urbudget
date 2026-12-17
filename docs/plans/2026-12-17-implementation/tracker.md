# Implementation tracker

[Assignment board](README.md) · [Master plan](2026-12-17-urbudget-implementation-plan.md) · [Loan records](loan-records.md) · [Agent rules](agent-rules.md) · [Gemini handoff](gemini-localization.md)

This file is the single place to resume the release work. Keep it current after every integration.

## Baseline

| Item | Value |
| --- | --- |
| Reviewed baseline | `a58384ea18d2890a3affdd163f9c05a51cbc34af` |
| Remote `main` at start | `6d88dc5d62e03c0938237475ab16763970fd36cf` (differs from the baseline only in `docs/`) |
| Integration branch | `claude/release-2026-12-integration`, started from `6d88dc5d` |
| Started | 17 December 2026 |
| Host | macOS, Xcode 27.1, 14 CPUs, 48 GB, iPhone 17 simulator `445B4CA7-238C-4901-AE5B-806579704DCD`, Android AVDs `urbudget_phone` and `urbudget_fold` |

### Baseline results at `6d88dc5d`

| Suite | Command | Result |
| --- | --- | --- |
| Rust core and services | `cargo test --locked -p urbudget-core -p urbudget-services` (from `crates/`) | 1,055 passed, 0 failed, 2 ignored. Core library 675, core integration 52, services library 314, services integration 14. |
| Desktop types | `npx tsc --noEmit -p tsconfig.json` (from `desktop/`) | Clean |
| Desktop UI | `npx vitest run` (from `desktop/`) | 1,203 passed in 103 files |
| Android JVM | `bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` (JDK 21) | 615 passed in 60 suites |
| iOS | `xcodebuild … -destination id=445B4CA7… test` | 415 tests, 0 failures |
| Not run at baseline | Tauri `performance` (ignored), Android lint/release/instrumented, iOS Release build, iPad, sync harness, `check-translations.mjs` | Run at the candidate |

No pre-existing failures.

## Requests

Searched every status on 17 December 2026. Requests 31 (what the everyday estimate is made of) and 32 (savings groups in every language) are related to F11/B06 but are different ideas, so they were left unchanged. Added one `us` request per planned idea, all `building`:

| Request | Idea | Request | Idea |
| ---: | --- | ---: | --- |
| 35 | Subcategories | 46 | B05 purchase starts in a budget account |
| 36 | Loan payoff plans | 47 | B06 group rename and Forecast |
| 37 | C02 opening balance sign | 48 | B07 shortfall across month end |
| 38 | C03 card payment source | 49 | B08 overdue date on widgets |
| 39 | C01/C04 account sections | 50 | F05 reconciled entries |
| 40 | C05 rename with payment category | 51 | F07 saved views |
| 41 | C06 loan eligibility | 52 | F08 Quick assign limit |
| 42 | B01 corrected payee | 53 | F11 Forecast treatment |
| 43 | B02 bill on its due date | 54 | F16 hide amounts |
| 44 | B03 unrelated bank match | 55 | F18 weekly check-in |
| 45 | B04 desktop editors agree | 56 | F19 short-bill window |

When a PR exists, add its link to each request's details.

## Assignments

| Brief | Wave | Agent / branch | Status | Integrated at | Notes |
| --- | --- | --- | --- | --- | --- |
| 01 storage, sync, F05 | 1, 2 | wave 1: format floor, storage protocol 4, adoption, update-required access, patches, edit review, F05 core. Wave 2a: sync_merge, cloud, import_sync, conflict views. Wave 2b: client prompts, F05 UI, guarded Undo, proposals | wave 1 and 2a merged; wave 2b running | 511d31d2, ebe1ed2f | Protocol 2 end to end and older published builds still to run. |
| 02 accounts | 1 | wave-1 agent: whole brief on all platforms | wave 1 merged; open items assigned: lifecycle impact engine (05 w2) and client display (01 w2b), card-payment revision from clients (01 w2b), competing-name review (01 w2a) | b68210d6 | |
| 03a subcategories and entry | 1, 2 | wave 1: Rust core + client read models; B01/B04 provenance + editor split identity. Wave 2: management, one picker, editors write the child, register path, remaps | wave 1 merged; wave 2 running | 62c6b80b, a34aead3 | |
| 03b rules, reimbursements, conversion | 2 | whole brief: payee/rule commands, contracts for 03a/04/09, reimbursements, replacement and conversion | running from `a34aead3` | — | |
| 04 imports | 2 | B03, review UIs, reviewed SMS wrapper, rules/refund evidence, `assistant/sms.rs` | running from `a34aead3`; merges 03a/03b when told | — | |
| 05 occurrences and loan posting | 1, 2 | wave 1: calendar context, loan records, charges/classifier, occurrences, timeline, reads. Wave 2: twelve typed loan writes, planned charges, lifecycle impact, `sections.loans` | waves 1 and 2 merged; client screens are 06 (wave 3) | fba40d08, b7d12107 | Callers must pass only new payment IDs to charge generation (no saved "estimate removed" marker). |
| 06 payoff screens | 3 | — | not started | — | |
| 07 funding and Forecast | 1, 2 | wave 1: F11/B06 and F08 on all platforms. Wave 2: context threading, effective target, reservations, Quick assign loan stages, B02 | wave 1 merged; wave 2 running | 4fb86624 | |
| 08 reports, views, read tools | 1, 2 | wave 1: spending visitor and F07 saved views. Wave 2: breakdown, selector, CSV, report origin, assistant/MCP reads, `project_loan` | wave 1 merged; wave 2 running | 1dc77e4c | |
| 09 widgets and reminders | 1 | wave-1 agent: F18, snapshot contract (F19, B08), phones | wave 1 merged; wave 2 after 07 wave 2 (funding) and 03a/03b (usual pair) | 7f6faf8b | |
| 10 privacy | 1 | wave-1 agent: steps 1–4 on all platforms | wave 1 merged; sweep of new surfaces in wave 3 | b8201034 | |
| UI references | 1 | baseline captures and reference map | merged (`ui-references.md`; 196 captures in `reports/release-2026-12/reference/`, git-ignored) | 02e5e81e | |

## Integration log

| When | Merged | Result |
| --- | --- | --- |
| 2026-12-17 | 05 wave 1 (`worktree-agent-abb95a7bf829a70bf`, 4 commits) at `fba40d08` | Conflict in the `commands.rs` method-list test (union). Agent: core lib 712 (1 expected i18n, 6 messages), integration/services/adapters passed. Report `reports/05-wave1.md`. |
| 2026-12-17 | 07 wave 1 (`worktree-agent-a656ad5cc3d474c48`, 5 commits) at `4fb86624` | Conflicts: `bridge.ts` imports/wrappers and Android strings (union). Combined 09+02+05+07: Rust 1,130 passed, 1 expected i18n failure; desktop tsc clean, vitest 1,217 passed + 13 expected catalog failures. |
| 2026-12-17 | 01 wave 1 (`worktree-agent-ac7369a4ed1784b52`, 3 commits) at `511d31d2` | Conflicts in `fresh_start.rs`, `lib.rs`, `workflows.rs` (union). No remaining use of the removed version constants. Rust 1,160 passed (1 expected), desktop 1,218 (13 expected). |
| 2026-12-17 | 03a part 1 wave 1 (`worktree-agent-a200000b4dc60b873`, 5 commits) at `62c6b80b` | `store.rs`: 01 moved the draft diff into its review branch; 03a's `check_patch` call placed after that diff by hand. pbxproj union. |
| 2026-12-17 | 08 wave 1 (`worktree-agent-aa7ae33e1ceae5fef`, 5 commits) at `1dc77e4c`, fix `1f7d5128` | `lib.rs` and Android strings (union). Semantic conflict: 08's detail rows carry `subcategoryId`, so 03a's figures test now compares rows without that field. Rust 1,190 passed (1 expected), desktop 1,234 (13 expected), Tauri check clean. Wave 2 started from `1f7d5128`. |
| 2026-12-17 | UI references (`worktree-agent-ac704bf85022656b2`) at `02e5e81e` | Documentation only. Platform suites at `df2768c4`: Android 650 run, 1 expected `StringResourcesTest` failure; iOS 453 passed. |
| 2026-12-17 | 10 wave 1 (`worktree-agent-ae91deb0e846cbb68`, 5 commits) at `b8201034` | Import-line conflicts in six files (union; `BudgetInspector.tsx` combined by hand). Desktop tsc clean, vitest 1,249 (13 expected); Android 656 run (1 expected); iOS 459 passed. |
| 2026-12-17 | 03a part 2 wave 1 (`worktree-agent-a35a834c8b5c5ab88`, 7 commits) at `a34aead3` | `forms.tsx`: kept 03a's provenance block with 02's membership-based "needs a category" rule. `project.yml` build phase restored after union. Rust 1,196 (1 expected), desktop 1,294 (13 expected), Tauri clean, Android 667 run (1 expected), iOS 471 passed. Wave 2 for 03a, 03b and 04 started here. |
| 2026-12-17 | 01 wave 2a (`worktree-agent-a06aa986049e78fee`, 5 commits) at `ebe1ed2f` | Conflicts in the three conflict viewers and Android strings: 01's new date and loan lines combined with 10's exact-figures-inside-reveal; loan lines switched to exact formatters. Rust 1,220 (1 expected), desktop 1,295 (13 expected), Tauri clean, Android 668 run (1 expected), iOS 471 passed. |
| 2026-12-17 | 05 wave 2 (`worktree-agent-ae884c0ba553ddbf1`, 3 commits) at `b7d12107` | Clean merge, engine only. `uses_new_records` removed (format is the one floor). Loan-read `Review`/`Repair` variant fields now camelCase (no client read them). Rust 1,242 (1 expected, 3 new keys), Tauri clean. |
| 2026-12-17 | 02 wave 1 (`worktree-agent-a6bbaa63f059725b8`, 6 commits) at `b68210d6` | Conflict only in Android default strings (kept both blocks). Agent: Rust 1,067 (1 expected i18n), desktop 1,205 (13 expected catalog), Android 622 (1 expected), iOS 423. Report `reports/02-wave1.md`. |
| 2026-12-17 | 09 wave 1 (`worktree-agent-aa032231a450a3e41`, 8 commits) at `7f6faf8b` | Clean merge. Agent: Rust 1,064, iOS 423, Android 622 with 1 expected missing-translation failure (13 Brief 09 keys). Report `reports/09-wave1.md`. |

## Decisions and discrepancies

| Date | Topic | Decision | Evidence |
| --- | --- | --- | --- |
| 2026-12-17 | Baseline | Start from `6d88dc5d`; the only change since `a58384e` is documentation. | `git diff --stat a58384e 6d88dc5d` |
| 2026-12-17 | Check status policy | `passed` means the whole check ran green in automated tests on the platforms named; device and visual parts are listed under outstanding native checks. A check with only some parts run stays `unexecuted` (or `blocked` when it waits on another brief) with the passed parts named. | This table |
| 2026-12-17 | Schema floor source | `format::required` is the only floor function; `loan_records::uses_new_records` is to be removed or delegate (05 wave 2). A `legId` alone does not raise the floor: the plan assigns it inside the protected loan edit alongside `loanAllocations`. | `format.rs`, `loan-records.md` line 20 |
| 2026-12-17 | Disk | Host disk fell to 4.9 GB free during wave 1. Merged agents' build outputs and simulators are removed after each merge; agent rules now seed the Tauri target and require clean-up at the end. | `agent-rules.md` |
| 2026-12-17 | Privacy on wave-2 screens | Agents already running when 10 merged don't merge it mid-task: `Money.format`/`money()` mask by default, and the wave-3 privacy sweep covers inputs, charts, exports and text with figures on their new surfaces. Agents started after `b8201034` use 10's helpers directly. | `reports/10-wave1.md` section 3 |

## Open defects

| ID | Found by | Area | Description | Owner | Status |
| --- | --- | --- | --- | --- | --- |

## UI references

See [ui-references.md](ui-references.md) once captured. Each surface records the platform, closest existing screen, reused component or style and the reference capture.

## Text inventories

One file per brief in [inventory/](inventory/), including an explicit empty result. The consolidated inventory is built from these and checked against the integrated diff before the Gemini handoff.

## Acceptance checks (92)

Statuses are **passed**, **failed**, **blocked** or **unexecuted**. Each row names the revision, platforms, command or steps and evidence.

| Check | Owner | Status | Revision | Platforms | Evidence / reason |
| --- | --- | --- | --- | --- | --- |
| A1 | 03a | passed | 62c6b80b (agent) | Rust, desktop, Android, iOS unit | Legacy budget loads, saves and calculates as before; shared fixture on all four. |
| A2 | 03a | unexecuted | 62c6b80b (agent) | Rust | Engine part passed (46000/4000/4000; child-only change keeps every figure). Client pickers wave 2. |
| A3 | 03a | unexecuted | 62c6b80b (agent) | Rust | Engine part passed (credit −1500 / reserve 5000; cash RTA 48500). Client surfaces wave 2. |
| A4 | 08 | blocked | 1dc77e4c (agent) | Rust | Visitor groundwork passed (line keys and children on all dimensions); breakdown/CSV wave 2 (08). |
| A5 | 03b | unexecuted | — | — | Not started |
| A6 | 03b | unexecuted | — | — | Not started |
| A7 | 08 | blocked | 1dc77e4c (agent) | Rust | Split ordinals and transfer legs passed; child-only search and detail wave 2. |
| A8 | 03a | unexecuted | 62c6b80b (agent) | Rust | Engine part passed (stable ID across rename/archive/restore, posts while archived). Client UI wave 2. |
| A9 | 08 | unexecuted | — | — | Not started |
| A10 | 03b | unexecuted | — | — | Not started |
| A11 | 01 | passed | ebe1ed2f (agent) | Rust, services (protocol-1 engine) | Keyed definitions merge by ID with parent; labels reattach by `legId` or proven structure. |
| A12 | 01 | unexecuted | ebe1ed2f (agent) | Rust | Merge side passed; import match parts with 04. |
| A13 | 03b | unexecuted | — | — | Not started |
| A14 | 03b | unexecuted | — | — | Not started |
| A15 | 01 | blocked | ebe1ed2f (agent) | — | Needs the published older builds. |
| A16 | 03a | unexecuted | a34aead3 (agent) | Rust, desktop UI tests; Android/iOS helper tests | Engine and desktop row/form/schedule passed; phone editors at helper level. Resizing and label-only dirty state wave 2. |
| A17 | 04 | unexecuted | — | — | Not started |
| A18 | 04 | unexecuted | — | — | Not started |
| A19 | 01 | blocked | 511d31d2 (agent) | Rust, services | Needs payee rules with subcategories (03b) and phone UIs; old-writer refusal covered. |
| A20 | 03a | unexecuted | 62c6b80b (agent) | Rust | Engine part passed (templates lose a changed parent's child, `legId` not copied). Schedule editors wave 2. |
| A21 | 08 | unexecuted | — | — | Not started |
| A22 | 09 | unexecuted | — | — | Old-snapshot part passed; The usual/Quick add wait on 03a/03b. |
| A23 | 03b | unexecuted | — | — | Not started |
| A24 | 08 | unexecuted | — | — | Not started |
| A25 | 08 | unexecuted | — | — | Not started |
| A26 | 03a | unexecuted | 62c6b80b (agent) | Rust | Engine core passed (status fast path; stale choice cleared). Client parts wave 2. |
| A27 | 03b | unexecuted | — | — | Not started |
| A28 | 03b | unexecuted | — | — | Not started |
| A29 | 01 | passed | ebe1ed2f (agent) | Rust, services | Payee category and child merge as one pair; crossed pair never saved. |
| A30 | 03b | unexecuted | — | — | Not started |
| A31 | 04 | unexecuted | — | — | Not started |
| A32 | 08 | blocked | 1dc77e4c (agent) | Rust | Line keys and child IDs in place; archived/plain rows and multi-parent selectors wave 2. |
| A33 | 08 | unexecuted | — | — | Not started |
| A34 | 08 | unexecuted | — | — | Not started |
| A35 | 01 | unexecuted | ebe1ed2f (agent) | Rust, services (protocol 1) | Automatic resolution with typed recovery list passed; restore through Backups and protocol 2 unexecuted. |
| A36 | 03a | passed | 62c6b80b (agent) | Rust | IDs allocated, checked and retried without duplicates; readable older IDs load. |
| C01 | 02 | passed | b68210d6 (agent) | Rust, desktop, Android, iOS unit | Shared fixture `shared/fixtures/accounts.json` c01 on all four. |
| C02 | 02 | unexecuted | b68210d6 (agent) | Rust, desktop, iOS; Android helper only | Rust, desktop and iOS parts passed (300/−300/0/credit on create and setup). Android form tests and sign-preview capture unexecuted. |
| C03 | 02 | unexecuted | b68210d6 (agent) | Rust, desktop, iOS; Android helper only | Rust, desktop and iOS parts passed (zero income, 300 reserve used, stale source refused). Android sheet unexecuted. |
| C04 | 02 | passed | b68210d6 (agent) | Rust, desktop, Android, iOS unit | Within-section moves, cross-section refused. YNAB refresh order unexecuted. |
| C05 | 02 | unexecuted | b68210d6 (agent) | Rust, desktop, iOS | Rename + clear limit in one patch and undo passed. Competing-name sync review: 01 wave 2a. |
| C06 | 02 | passed | b68210d6 (agent) | Rust, desktop, Android, iOS unit | iOS loan entry fixed. |
| L01 | 06 | unexecuted | — | — | Not started |
| L02 | 05 | unexecuted | b7d12107 (agent) | Rust | Engine passed (`loanSavePlan`, timeline, exact cents). Screens: 06. |
| L03 | 05 | unexecuted | b7d12107 (agent) | Rust | Engine passed (payments with allocation, rematch). Screens: 06. |
| L04 | 05 | unexecuted | b7d12107 (agent) | Rust | Engine passed ($11,610 gross vs split). Category balance in clients: 06/07. |
| L05 | 07 | unexecuted | — | — | Not started |
| L06 | 07 | unexecuted | — | — | Not started |
| L07 | 05 | unexecuted | b7d12107 (agent) | Rust | Engine passed (gross → split → gross via `loanReshapePayment`). Editors: 03a/06. |
| L08 | 01 | unexecuted | 511d31d2 (agent) | Rust, services | Newer file only read; library keeps it closed. Update-required UI: 01 wave 2b. |
| L09 | 01 | unexecuted | 511d31d2 (agent) | Rust, services | Two budgets, adopt one, undo; rollback; protocol-1 refusal; restore floor passed. Sync/merge parts: 01 wave 2a. |
| L10 | 05 | unexecuted | b7d12107 (agent) | Rust | Engine passed (damaged terms, repairs list). Screens: 06. |
| L11 | 07 | unexecuted | — | — | Not started |
| L12 | 06 | unexecuted | — | — | Not started |
| X01 | 01 | unexecuted | 511d31d2 (agent) | Rust, services | Only the adopted budget changes; F11 alone stays 2/3; first adoption with verified backup passed. UI and sync parts wave 2. |
| X02 | 01 | unexecuted | 511d31d2 (agent) | Rust, services | Old connection refused after adoption; protocol 1 refuses schema 3. Conflict screens and declined move wave 2. |
| X03 | 01 | unexecuted | ebe1ed2f (agent) | Rust | Loan and subcategory merge units passed; third-device purchase/import case not run. |
| X04 | 03b | unexecuted | — | — | Not started |
| X05 | 04 | unexecuted | — | — | Not started |
| X06 | 07 | unexecuted | — | — | Not started |
| X07 | 10 | unexecuted | b8201034 (agent) | desktop, Android, iOS (code/unit) | Launch, resume, register drill, sync recovery, exports, loan chart passed in tests; new screens from other briefs and real VoiceOver/TalkBack pending. |
| X08 | 05 | unexecuted | b7d12107 (agent) | Rust | Engine part passed; client and sync parts with 03a/01. |
| X09 | 09/08 | unexecuted | 1dc77e4c (agent) | desktop, Android, iOS unit | Saved-view part passed (08); travel, check-in and widget parts pending (09). |
| X10 | 01 | unexecuted | ebe1ed2f (agent) | Rust, desktop, Android, iOS suites | Existing suites unchanged on every merge; older published builds not run. |
| X11 | 08 | unexecuted | — | — | Not started |
| X12 | 08 | unexecuted | — | — | Not started |
| X13 | 05 | unexecuted | b7d12107 (agent) | Rust | Residual posting passed (`loanPostResidual`, schedules post only what is owed). |
| X14 | 05/07 | unexecuted | b7d12107 (agent) | Rust | Engine gives 800/800/900; 600/600/700 after 07 subtracts the 200 carry (07 wave 2). |
| X15 | 07 | unexecuted | — | — | Not started |
| X16 | 04 | unexecuted | — | — | Not started |
| X17 | 09 | unexecuted | — | — | Nine bills, fifth occurrence, window, old cache passed; funding parts wait on 07. |
| X18 | 01 | passed | 511d31d2 (agent) | services | Undo/Redo of a protected change refused without approval in both replay forms; stacks unchanged; peek read-only. Desktop/phone UI: 01 wave 2b. |
| X19 | 01 | unexecuted | ebe1ed2f (agent) | Rust, services (protocol 1) | Engine and protocol-1 outcomes passed (exact chosen member set, local/cloud choice). Protocol 2 end to end unexecuted. |
| X20 | 02 | passed | b68210d6 (agent) | Rust, desktop, Android, iOS unit | Type survives Fresh Start; screen capture unexecuted. |
| X21 | 05 | unexecuted | b7d12107 (agent) | Rust | Engine passed (planned charges, retries, deletion without evidence suppresses). Import paths with 04. |
| X22 | 05 | unexecuted | b7d12107 (agent) | Rust | Engine passed; screens 06. |
| X23 | 01 | unexecuted | 511d31d2 (agent) | Rust, services | Later = no approval leaves everything unchanged. Prompt UI wave 2b. |
| B01 | 03a | passed | a34aead3 (agent) | Rust, desktop (incl. UI tests), Android, iOS (shared scenarios) | 24 shared payee-choice scenarios on every client; desktop pointer/keyboard/blur/Save & add another. Phone screens not driven. |
| B02 | 07 | unexecuted | — | — | Not started |
| B03 | 04 | unexecuted | — | — | Not started |
| B04 | 03a | passed | a34aead3 (agent) | Rust, desktop (incl. UI tests), Android, iOS (shared scenarios) | Same scenarios; row-to-form hand-off on desktop. Phone screens not driven. |
| B05 | 02 | passed | b68210d6 (agent) | Rust, desktop, Android, iOS unit | 17 fixture contexts. |
| B06 | 07 | passed | 4fb86624 (agent) | Rust, desktop, iOS, Android unit | `forecast_treatment::tests` rename/choices/deltas/reset; Automatic keeps the savings-group heuristic; reason text tests on three clients. Device capture unexecuted. |
| B07 | 09 | unexecuted | — | — | Unknown case passed; known/partial wait on 07 reservations. |
| B08 | 09 | passed | 7f6faf8b (agent) | Rust, iOS, Android unit | Rust 90 SAR Dec 18 case; iOS/Android decoding tests. Device rendering not checked. |
| F05 | 01 | unexecuted | 511d31d2 (agent) | Rust, services | Engine and services passed (`reconciled::tests`, 300/90 → 112). Switch, review dialog and guarded Undo UI: 01 wave 2b. |
| F07 | 08 | passed | 1dc77e4c (agent) | desktop, Android JVM, iOS XCTest | `savedViews.test.tsx` 12/12, `SavedViewsTest` 13/13, `SavedViewsTests` 13/13. Device runs unexecuted. |
| F08 | 07 | unexecuted | 4fb86624 (agent) | Rust, desktop, iOS; Android unit | 300 vs 500, 250 vs 100 with 150 protected, commit rechecks passed. Loan repeat waits on 07 wave 2. |
| F11 | 07 | passed | 4fb86624 (agent) | Rust, desktop, iOS, Android unit | 11 Rust tests (history 0–3 months, typed total, schedules, weekly math, ineligible kinds, merge); F11 alone keeps schema 2 (01 X01 test). Device capture unexecuted. |
| F16 | 10 | passed | b8201034 (agent) | desktop, Android, iOS unit/component | Setting is device-only, never in budget/sync/assistant; masks, reveal scopes, covers, copy/export confirm. Screen readers and app-switcher previews unexecuted. |
| F18 | 09 | passed | 7f6faf8b (agent) | iOS, Android unit | Next-occurrence math, DST, TZ, single request. Delivery on device unexecuted. |
| F19 | 09 | passed | 7f6faf8b (agent) | Rust, iOS, Android unit | 3/7/14 boundaries, invalid values refused. |
