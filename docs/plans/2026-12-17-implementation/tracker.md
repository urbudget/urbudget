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
| 01 storage, sync, F05 | 1, 2 | wave 1: format floor, storage protocol 4, adoption, update-required access, patches, edit review, F05 core. Wave 2a: sync_merge, cloud, import_sync, conflict views. Wave 2b: client prompts, F05 UI, guarded Undo, proposals | waves 1, 2a and 2b merged | 511d31d2, ebe1ed2f, 1c45906d | Protocol 2 end to end and older published builds still to run. |
| 02 accounts | 1 | wave-1 agent: whole brief on all platforms | wave 1 merged; open items assigned: lifecycle impact engine (05 w2) and client display (01 w2b), card-payment revision from clients (01 w2b), competing-name review (01 w2a) | b68210d6 | |
| 03a subcategories and entry | 1, 2 | wave 1: Rust core + client read models; B01/B04 provenance + editor split identity. Wave 2: management, one picker, editors write the child, register path, remaps | waves 1 and 2 merged; editor follow-ups in wave-3 integration (keepCategory, A10 paths, joined-piece tests); loan reshaping moved to 06 | 62c6b80b, a34aead3, e0ce64f1 | |
| 03b rules, reimbursements, conversion | 2 | whole brief: payee/rule commands, contracts for 03a/04/09, reimbursement by child, conversion | merged; client follow-ups in wave-3 integration | 574db9b2 | Sync merge of payees/rules assigned to 01 integration. |
| 04 imports | 2 | B03, review UIs, reviewed SMS wrapper, rules/refund evidence, `assistant/sms.rs` | wave 2 merged; integration pass (pickers, 03b evidence, X05, F05 in imports) in wave 3 | 13468853 | |
| 05 occurrences and loan posting | 1, 2 | wave 1: calendar context, loan records, charges/classifier, occurrences, timeline, reads. Wave 2: twelve typed loan writes, planned charges, lifecycle impact, `sections.loans` | waves 1 and 2 merged; client screens are 06 (wave 3) | fba40d08, b7d12107 | Callers must pass only new payment IDs to charge generation (no saved "estimate removed" marker). |
| 06 payoff screens | 3, 4 | whole brief on all clients, mobile Balance Sheet loan rows, loan-payment reshape sheet (L07). Wave 2: waivers, `loanAllocate` at entry, repair actions, phones' Forecast → plan, form state, Android statement test, engine quote defects, help examples | merged (`reports/06-wave2.md`) | cac1055e | Wave 2 done: waivers, repairs with answers, L03 allocation, phones' Forecast → plan, A3-1/2/5/6/7/9, A5-04…08, iPhone What if. |
| 07 funding and Forecast | 1, 2 | wave 1: F11/B06 and F08 on all platforms. Wave 2: context threading, effective target, reservations, Quick assign loan stages, B02 | waves 1 and 2 merged; widgets switch to reservations in 09 wave 2 | 4fb86624, bf4ea282 | Day-aware totals after an edit assigned to 01 integration. |
| 08 reports, views, read tools | 1, 2 | wave 1: spending visitor and F07 saved views. Wave 2: breakdown, selector, CSV, report origin, assistant/MCP reads, `project_loan` | waves 1 and 2 merged; Activity by child and phone pinned month done in the editors integration; mobile loan rows moved to 06 | 1dc77e4c, fbf2d483, 7e3cf2a3 | |
| 09 widgets and reminders | 1, 3 | wave-1 agent: F18, snapshot contract (F19, B08), phones. Wave 2 (in wave 3): reservations, occurrences, The usual pair, X17 | waves 1 and 2 merged | 7f6faf8b, b22788d6 | Missed loan installment's open extra shown inside the same bill (plan 8.5 silent): lead accepted. |
| 10 privacy | 1 | wave-1 agent: steps 1–4 on all platforms | wave 1 merged; sweep of new surfaces in wave 3 | b8201034 | |
| Integration: imports | 3 | 03a picker in imports, 03b evidence for additions, X05 with 05, classifier fix, F05 in import flows | merged | 051f3a42 | |
| Integration: subcategory editors and reports | 3 | keepCategory, one selector, Activity by child, pinned month on phones, conflict paths, joined-piece tests (upgrade, stale preview), A10/A14 paths | merged | 7e3cf2a3 | Settled by the lead: schedule posting never runs payee rules (only a new transaction saved through `upsert_transaction` does), so a posted occurrence keeps its template's line. |
| Integration: storage and sync | 3 | payees/rules in sync merge, day-aware totals, coverage conflicts, YNAB repair, Later consistency, F05 transfer side, X18/A28 tests | merged | 6948e746 | X13 race fixed; merge speed back near baseline. |
| QA tooling | 3 | accounting invariant, performance before/after, labeled QA budget, sync harness with old release builds | merged | 35506086 | X13 defect and merge speed with storage integration. |
| Help and guide | 3 | subcategory help and links, assistant guide, Explain this number and check-in for loans, getting started; loan lesson after 06 | merged (`reports/help-wave3.md`) | 14a097da | 115 Rust keys in `inventory/help.md`. iPhone/Android Learn more taps and iPhone check-in Assign → Move money go to the visual run. Guide topics for 06 wave 2 (waivers, repairs, phones' Open plan) to update after 06 merges. |
| Review 2: storage, migrations, sync, recovery, compatibility | 4 | independent review of upgrade paths, sync merge, backups and older builds against 3.1–3.5, 5, 8.2, 9.4 | done (`08a91d15`, `reviews/area2-storage-sync.md`): 1 major, 3 minor; 11 harness checks really ran and passed, plus A15/A19/X02/X23 against the released build | `c39b1b44` (report and failing tests) | A2-F1/F2/F4 to a review 2 fixer; A2-F3 waits on the owner's decision. |
| Review 1: financial calculations | 4 | independent review of engine and client money paths against the plan | done (`08fb2dad`, `reviews/area1-financial.md`): 4 major (R1-01…04) | — | Fixes assigned to a 07 review-fixes agent running from `92ea8336` with the four tests. |
| 07 review fixes | 4 | R1-01…04 and A3-8 in funding, Forecast and reservations, with tests; Forecast reason "loan" on all clients | merged (`reports/07-review-fixes.md`) | a428aa3a | Left (minor, in report): last occurrence before payoff projected without the posting cap; non-transfer templates; template category ≠ plan category; occurrence >1 month early; future-dated payoff; loan payments entered as expenses. |
| Review 4: subcategories, imports, editing, rules | 4 | independent review | done, merged | 30573132 | 2 minor (R4-F1, R4-F2), both fixed by the lead in `a7ee38df`. |
| Review 3: loans | 4 | independent review of loan identity, charges, partial payments and funding | done (`0732fa92`, `reviews/area3-loans.md`): 1 critical, 4 major, 4 minor | — | A3-1/2/5/6/7/9 to 06 wave 2; A3-8 to the funding fixer; A3-3/A3-4 to a loan write-boundary fixer. |
| Review 5: cross-platform, navigation, accessibility | 4 | independent review | done (`4eba61a7`, `reviews/area5-cross-platform-a11y.md`): 1 major, 8 minor | — | A5-04…08 to 06 wave 2; A5-01/02/03/09 and the declined-edit message on desktop and iOS to a review 5 fixer. |
| Reviews 2, 7 and visual (6) | 4 | storage and sync after its integration pass; performance, privacy and regressions last; visual capture and reviewer after 06 wave 2 | queued | — | |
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
| 2026-12-17 | 08 wave 2 (`worktree-agent-a69a7e9fb4500ce0f`, 9 commits) at `fbf2d483` | `Register.tsx`: 08's child search kept with 10's exact figures in search text; `bridge.ts`: new subcategory export also asks before writing real values while hidden. |
| 2026-12-17 | 01 wave 2b (`worktree-agent-ad3eb7c8a6aa780c3`, 8 commits) at `1c45906d` | `App.tsx` (privacy prompt and the review dialogs both kept), `CardPayment.tsx` imports, inventory and strings (union). With 08: Rust 1,259 (1 expected), desktop 1,314 (13 expected), Tauri clean, Android 674 run (1 expected), iOS 476 passed. 06 started here. |
| 2026-12-17 | 03b (`worktree-agent-a79472187a46dfbc9`, 11 commits) at `574db9b2` | `commands.rs` read list (both), `format.ts` error prefixes (01's and 03b's codes), iOS `SubcategoriesTests` (both test groups). 03b's stale preview keys share `STALE_PREVIEW:` with 01's review (by plan); the phones run 03b actions inside the store's save, where 01's layer also catches it: integration tests assigned (wave 3). |
| 2026-12-17 | 03a wave 2 (`worktree-agent-a59c92da36484045d`, 8 commits) at `e0ce64f1` | `payee_choice.rs`: 03b's shared resolver with 03a's line eligibility; Android `BudgetSheets.kt` (delete and subcategories sections both). |
| 2026-12-17 | 07 wave 2 (`worktree-agent-aaec665abb8c19d71`, 9 commits) at `bf4ea282` | `useBudget.ts` imports (01's review and 07's calculation day). |
| 2026-12-17 | 04 wave 2 (`worktree-agent-a62ff25d97ae5e2c1`, 11 commits) at `13468853` | `assistant/sms.rs`: 08's payees-only spec and call with 04's refusal of extra keys and child stripping; 04's duplicate spec removed. Android `subcategory_none`/`subcategory_name` defined twice (03a and 03b), fixed in `76ed94db`. Rust 1,325 (1 expected), desktop 1,355 (13 expected), Tauri clean, Android 692 run (1 expected), iOS 492 passed. |
| 2026-12-17 | QA tooling (`worktree-agent-ad6a5a3953da57366`, 4 commits) at `35506086` | Clean. Its reimbursement invariant predated 03b's split by child; compared by outcome between labeled and plain as the plan says (`337ba749`). Harness on macOS, local Worker only: 13 checks passed, X13 failed (assigned). Sync merge 28–44% slower than baseline (assigned). |
| 2026-12-17 | 09 wave 2 (`worktree-agent-a33c7e3e74f31bc20`, 6 commits) at `b22788d6` | Clean. `project.yml` widget sources fixed (`20b58fc9`). Rust 1,341, desktop 1,355, Tauri clean, Android 696 run, iOS 498 passed (expected translation failures only). Help agent started here. |
| 2026-12-17 | Imports integration (`worktree-agent-abd2c2484958fb2d2`, 12 commits) at `051f3a42` | Clean. Import loan questions and fee/escrow statement split handed to 06. |
| 2026-12-17 | Review 2 report and failing tests at `c39b1b44`; iPhone Reimburse (`worktree-agent-acc92f213d797d0bc`) at `d4f4617d`, Android Reimburse (`worktree-agent-adcfd4e3f3e6b57bc`) at `78fbccc2` | Clean merges, one Swift and one Kotlin file. iOS 525 passed; Android 726 run, 1 failed (`StringResourcesTest` by design; `Reimburse.kt` recompiled). Rust and desktop unchanged since `86e575a4` apart from review 2's three failing tests (expected until its fixer lands). Agents: iOS 525 on their own simulator; Android 725/726 and the connected `EngineEditUiTest#reimburseCardPurchaseAndReverseItsDeposit` on a throwaway emulator. |
| 2026-12-17 | Lead fix `dcb6e80c` (desktop loan register crash), loan write-boundary fixer (`worktree-agent-a954098f089977edb`, 4 commits) at `d752278c`, Reimburse redesign `86e575a4` | Clean merge. Rust 1,424 passed, 1 failed (i18n by design; A3-3 and A3-4 now pass); tsc clean, desktop 1,384 passed, 13 failed (catalog by design); Tauri check clean, tests compile (`performance.rs` changed; not run: L11 timings belong to review 7's quiet-machine pass); Android 726 run, 1 failed (`StringResourcesTest` by design; engine rebuilt); iOS 525 passed. |
| 2026-12-17 | 06 wave 2 (`worktree-agent-a1863959a7a73701d`) at `cac1055e`, then the funding fixer (`worktree-agent-a81488a3de8d0506b`) at `a428aa3a`, then `174ae0a4` (guide: iPhone What if) | Both clean. Rust 1,416 passed, 3 failed (i18n by design; A3-3, A3-4 owned by the write-boundary fixer). tsc clean. Desktop 1,383 passed, 14 failed (catalog ×13; `ReportScope` "keeps the income visible" timed out under load average ~300 while the report was loading, 12/12 twice in isolation). Tauri check clean. Android 726 run, 1 failed (`StringResourcesTest`). iOS 525 passed. `assistant::guide` 3 passed after `174ae0a4`. |
| 2026-12-17 | Review 5 fixes (`worktree-agent-a06004dec55bcc6d6`, 5 commits) at `ba20075f`, then lead fix `058bca24` | Clean. tsc clean, desktop 1,378 passed (16 expected: catalog ×13, `LoanPlurals.review` ×3 until 06 fixes A5-04), Android 719 run, iOS 522 passed. No Rust changed since the Rust run at `14a097da`. |
| 2026-12-17 | Help and guide (`worktree-agent-a14a75aa6f3a0922f`, 13 commits) at `14a097da` | Clean. Rust 1,388, tsc clean, desktop 1,374, Tauri check clean, Android 714 run, iOS 519 passed (expected translation failures only). |
| 2026-12-17 | Storage and sync integration (`worktree-agent-ae2bda7e419bbd9c5`, 14 commits) at `6948e746` | iOS `BudgetStore.swift` comment conflict combined; a held import now keeps today's day like other held edits. Rust 1,381, tsc clean, desktop 1,373, Tauri tests pass, Android 714 run, iOS 519 passed (expected translation failures only). `sync-v2-checks.mjs --only X13,X03,A29,X21`: 4 PASS (local Worker, protocol 2, current builds). |
| 2026-12-17 | Review 4 (`worktree-agent-a2eaef6e6a2f9257b`) at `30573132`, lead fixes `a7ee38df` | Clean merge. `bank_import::apply` and `accounts::update` settle children themselves; a payee rule leaves money in marked Ready to Assign. Rust 1,367, desktop 1,373, Tauri clean, Android 713 run, iOS 519 passed (expected translation failures only). |
| 2026-12-17 | 06 payoff screens (`worktree-agent-a1863959a7a73701d`, 15 commits) at `ced7ade5`, then `818cac36` | Android strings (union, no duplicate names). `818cac36` commits the XcodeGen-generated Xcode project (same 156 build files; `ios/README.md`). Rust 1,363, desktop 1,373, Tauri clean, Android 713 run, iOS 519 passed (expected translation failures only). Gaps sent to 06 wave 2: waivers, early allocation at entry, repair actions, phones' Forecast link, form state across background and fold, Android statement test, two engine quote defects. Lead decision: "interrupted edits recoverable" means retry-safe saves and form state that survives backgrounding, rotation and folding; no client keeps a half-typed form across a restart, so the plan form need not. |
| 2026-12-17 | Subcategory editors integration (`worktree-agent-ab194909913c4a930`, 6 commits) at `7e3cf2a3` | Android strings (union). Phones now treat `STALE_PREVIEW:` as a review only when the edit carried a review's key, which settles the 03b/01 overlap; the imports' approval loop is unaffected (a stale key comes back as a new review). YNAB refresh conflict paths through one localizable isolating message (`lead.md` inventory). Rust 1,351, desktop 1,368, Tauri clean, Android 709 run, iOS 512 passed (expected translation failures only). |
| 2026-12-17 | 02 wave 1 (`worktree-agent-a6bbaa63f059725b8`, 6 commits) at `b68210d6` | Conflict only in Android default strings (kept both blocks). Agent: Rust 1,067 (1 expected i18n), desktop 1,205 (13 expected catalog), Android 622 (1 expected), iOS 423. Report `reports/02-wave1.md`. |
| 2026-12-17 | 09 wave 1 (`worktree-agent-aa032231a450a3e41`, 8 commits) at `7f6faf8b` | Clean merge. Agent: Rust 1,064, iOS 423, Android 622 with 1 expected missing-translation failure (13 Brief 09 keys). Report `reports/09-wave1.md`. |

## Decisions and discrepancies

| Date | Topic | Decision | Evidence |
| --- | --- | --- | --- |
| 2026-12-17 | Baseline | Start from `6d88dc5d`; the only change since `a58384e` is documentation. | `git diff --stat a58384e 6d88dc5d` |
| 2026-12-17 | Check status policy | `passed` means the whole check ran green in automated tests on the platforms named; device and visual parts are listed under outstanding native checks. A check with only some parts run stays `unexecuted` (or `blocked` when it waits on another brief) with the passed parts named. | This table |
| 2026-12-17 | Schema floor source | `format::required` is the only floor function; `loan_records::uses_new_records` is to be removed or delegate (05 wave 2). A `legId` alone does not raise the floor: the plan assigns it inside the protected loan edit alongside `loanAllocations`. | `format.rs`, `loan-records.md` line 20 |
| 2026-12-17 | Disk | Host disk fell to 4.9 GB free during wave 1. Merged agents' build outputs and simulators are removed after each merge; agent rules now seed the Tauri target and require clean-up at the end. | `agent-rules.md` |
| 2026-12-17 | Loan plan form, "interrupted edits recoverable" (brief 06 step 4) | Saves are retry-safe (05's reused IDs, 01's stale review), and the plan form's typed values survive backgrounding, rotation and folding. No client keeps a half-typed form across an app restart, so the plan form need not either. | `reports/06-wave3.md` section 8; client code search for draft persistence |
| 2026-12-17 | Payee rules and money in marked Ready to Assign (review 4 F2) | Plan 3.6's "Manual choice" (an explicit Unassigned wins) and "New or reapplied rule" (keep today's criteria for fresh inflows) are read together: every editor marks a hand-picked Ready to Assign with `unassigned: true`, and imports add no mark, so a rule fills a fresh inflow nobody chose for and leaves a marked one. | `ledger::set_category`; `forms.tsx:941`, `TransactionEditor.swift:853`; `review_area4.rs` |
| 2026-12-17 | A declined review's message (brief 01 "Later"), done in `61b51890` and `058bca24` | Every client shows "Not saved. Your change is still here to try again." with Try again when a review is declined for an edit, an Undo or a Redo, as Android does since `9061601c`; desktop and iOS follow (review 5 fixer). | `reports/01-wave3.md` |
| 2026-12-17 | Help agent's observations | Not release defects: YNAB replace doesn't say subcategories are lost (the plan doesn't ask for it; lesson and assistant guide say it; offered as a follow-up). The 01 inventory wording it reported is already the switch's own wording (row 10, wave 3). iPhone's planner lacks the "What if" heading desktop and Android show: sent to 06 wave 2. | `reports/help-wave3.md` §9 |
| 2026-12-17 | Changed English under an unchanged key | 06 changed four Android texts in place (`payoff_review_next_installment`, `payoff_review_late_extra`, `payoff_keep_next`, `payoff_kept_next`; two now take a date). Coverage tests don't flag them, so the Gemini handoff lists every changed-in-place key for retranslation, from the inventories' "changed" rows. | `reports/06-wave2.md` §7 |
| 2026-12-17 | R1-04: one outflow for a planned loan | While a planned loan is owed, its category's own target adds nothing to the Forecast (reason "loan"); the plan's payment is the one outflow (plan 8.6). The target still counts for assigning and returns after payoff. Released apps show a hidden-category line for the new reason until updated. | `reports/07-review-fixes.md` |
| 2026-12-17 | Search UrBudget (Request 57) | The owner asked for app-wide search on top of this release. It lives on `lead/search` with its own tracker (`docs/plans/2026-12-17-search-review/tracker.md`) and takes this branch by merge; nothing from search enters `lead/merge`. | Owner's message, 17 Dec |
| 2026-12-17 | XcodeGen project | The committed `project.pbxproj` is the one XcodeGen generates from `project.yml` (`ios/README.md`); agents run `xcodegen` after adding Swift files instead of hand-merging. | `818cac36` |
| 2026-12-17 | Restore and first adoption (A2-F3) | A restore whose backup is in a newer format than the budget stays a trusted adoption: it upgrades after the pre-restore backup, with no upgrade prompt, as built in wave 1 (`format.rs` `restores_fresh_starts_and_received_copies_keep_the_floor`). This is an explicit exception to plan 5.2's "confirm before any first-use write"; synced devices on older apps then need the update. | Owner, 2026-12-17 |
| 2026-12-17 | Privacy on wave-2 screens | Agents already running when 10 merged don't merge it mid-task: `Money.format`/`money()` mask by default, and the wave-3 privacy sweep covers inputs, charts, exports and text with figures on their new surfaces. Agents started after `b8201034` use 10's helpers directly. | `reports/10-wave1.md` section 3 |

## Open defects

| ID | Found by | Area | Description | Owner | Status |
| --- | --- | --- | --- | --- | --- |
| X13-sync | QA tooling (`35506086`) | Sync, loans | Two devices posting a 150 partial and a full offline payment for one due date: the merge keeps one (`sync_merge/funding.rs::coverage`). Plan: keep both, review coverage. | Storage and sync integration | fixed: race in `794e6b80` (merged `6948e746`), late extras in `7f9bd275` (A3-2); harness PASS at `174ae0a4` |
| QA-merge-speed | QA tooling | Sync performance | Sync merge 28–44% slower than baseline on plain budgets, 50–63% on labeled ones (≈11 → 20 ms). | Storage and sync integration | fixed in `dc76235d`: labeled 24.9 → 12.5 ms, plain 14.1 → 10.3 ms (representative), results hashed identical |
| 06-quote-paid-off | 06 | Loans | A paid-off loan's quote still carries `suggestedPayment` and `firstOpen`; clients guard on `unavailable == "paidOff"`. | 06 wave 2 | fixed in `ca80f0cf` (merged `cac1055e`) |
| 06-quote-missed | 06 | Loans | A missed period's estimate projects from the past due date instead of today (L02). | 06 wave 2 | fixed in `ca80f0cf` (merged `cac1055e`) |
| R1-01 | Review 1 | Funding | A part-paid linked occurrence makes the category row ask for the paid part again; Quick assign over-assigns, Reduce Overfunding offers 0 (9.7, 9.8, X05, X06, L01). | 07 review fixes | fixed in `e55ce022` (merged `a428aa3a`) |
| R1-02 | Review 1 | Forecast | Forecast deducts the whole template for a part-paid or overdue occurrence; posting enters only the residual (9.8, X05, X13). | 07 review fixes | fixed in `e55ce022` (merged `a428aa3a`) |
| R1-03 | Review 1 | Forecast | Everyday estimate removes all spending in a loan's category, unrelated purchases included (9.8). | 07 review fixes | fixed in `e55ce022` (merged `a428aa3a`) |
| R1-04 | Review 1 | Forecast | An unlinked plan and its category's own dated target are two outflows; history removed twice (8.6, 9.8). | 07 review fixes | fixed in `e55ce022` (merged `a428aa3a`) |
| R5-tryagain | Review 5 fixer | Android Try again | After a declined Undo and then a new edit, Android's Try again would undo the new edit; desktop and iPhone refuse. | Lead | fixed in `058bca24`: `DeclinedChanges` keeps the budget and saved token; `EditReviewTest.tryAgainSendsNothingOnceSomethingElseWasSaved` |
| A3-3 | Review 3 | Loan write boundary | `validate_write` ran only for typed loan writes, so an ordinary edit of a matched payment's amount kept a stale allocation (January reads covered with 150 unpaid). Critical. | Loan write-boundary fixer | fixed in `3b33a5b0` (merged `d752278c`): every engine write path, patch step, store save, YNAB refresh and Undo/Redo checks loan records; clients show the refusal and keep the edit (`reports/05-review-fixes.md`). Explicit reassignment of a match is left for 06 |
| A3-1 | Review 3 | Loans, schedules | Early unmarked payment or Pay next installment, then the linked schedule posts the same installment again (700 toward 350). | 06 wave 2 | fixed in `7f9bd275` (merged `cac1055e`); review test passes |
| A3-2 | Review 3 | Loans, late extras | Automatic entry after a gap posts a late scheduled extra without review; `loanPostResidual` reviews it. | 06 wave 2 | fixed in `7f9bd275`: posted on the day it's entered, raising the same review (merged `cac1055e`) |
| A3-4 | Review 3 | Duplicates | Duplicate keeps loan match metadata (a copy moved to February still pays January). | Loan write-boundary fixer | fixed in `2570f6fc` (merged `d752278c`): a copy drops the match, charge and schedule-occurrence fields |
| A3-9 | Review 3 | Loans, due list | After payoff with a smaller last payment, the last installment keeps the full minimum: overdue, 297.74 missed bill in widgets and reservations. | 06 wave 2 | fixed in `7f9bd275` (merged `cac1055e`). Projection and reservation of the last occurrence still lack the posting cap: noted by the funding fixer, open minor |
| A3-8 | Review 3 | Funding | A December 30 occurrence paired with a January 1 installment is asked for twice (1,050 for two 350 transfers). | Funding fixer | fixed in `d57e4a56` (merged `a428aa3a`) |
| A3-5, A3-6, A3-7 | Review 3 | Loans | Confirm paid off checks the saved balance; delete-with-waiver retry refused; `useStatement` takes another period's estimate. Minor. | 06 wave 2 | fixed in `7f9bd275` (merged `cac1055e`) |
| A5-01 | Review 5 | Privacy | Phones' subcategory CSV export in a report drill skips the real-values warning while amounts are hidden (8.7, X07). Major. | Review 5 fixer | fixed in `9e29c537` (merged `ba20075f`); source scans on both phones check every file export asks first |
| A5-02, A5-03, A5-09 | Review 5 | Accessibility, wording | Phone picker subcategory rows read without Available, parent or selection; Android money-back notice gives the line count not 100; Android → literal in category replacement. Minor. | Review 5 fixer | fixed in `81ed6991`, `1922658f` (merged `ba20075f`). The 100-line limit is written in each client, not read from the engine (noted). Screen-reader runs on devices: visual review. |
| A5-04…A5-08 | Review 5 | Loan screens | Plural loan sentences; Android one cost line only; iPhone preview drops review warnings; iPhone no Edit plan link for an unfunded plan; Android loan screens keep yesterday. Minor. | 06 wave 2 | fixed (merged `cac1055e`); `LoanPlurals.review.test.tsx` passes |
| R4-F1 | Review 4 | Imports, subcategories | `bank_import::apply` kept a child on a purchase turned into a broker transfer on every path but the phones' `bankApply` (3.6). Same gap in `accounts::update` for an account type moving into the invested set. | Lead | fixed in `a7ee38df` (tests in `review_area4.rs`) |
| V-loan-crash | Visual capture | Desktop loan register | Any loan register with nothing to repair crashed to "Let's reopen your budget": `loan_reads.rs` leaves `repairs` out when empty (the phones read it that way), `LoanIssues` read `quote.repairs.length`. | Lead | fixed in `dcb6e80c`: `repairs` optional in `LoanRead`; the tests use the engine's shape and failed on the old component |
| U-reimburse | User | Desktop Reimburse dialog | Didn't look like the other dialogs: the receiving account in a tinted outlined box read as a second chosen option, a three-line expense with a large red amount, a "Money in" heading over the Date and From labels. | Lead | redesigned in `86e575a4` after Pay card, no new text; checked on a fixture page with the real component (light, dark, right to left, narrow; new, matching, recorded, partly and fully reimbursed). Real-window capture: visual capture agent |
| A2-F1 | Review 2 | Sync, format versions | A stale local copy becomes writable after a restart when the cloud copy is from a newer app: `open_store` clears the needs-update mark and no save checks it (5.4, L08). Major. | Review 2 fixer | open (fixer running; `review_area2.rs` in services fails ×2) |
| A2-F2 | Review 2 | Sync merge | Keeping this device's whole version uploads schema 2 over a schema-3 cloud copy: the whole-version fallback drops the merge's format floor (5.2, 5.3). | Review 2 fixer | open (fixer running; `review_area2.rs` in core fails) |
| A2-F3 | Review 2 | Restore | Restoring a schema-3 backup into a schema-2 budget upgrades it without the upgrade prompt; synced older devices lose access. Deliberate in wave 1 (`format.rs` test asserts it); plan 5.2 names no exception. | Owner | closed as intended: the owner chose to keep restore a trusted, silent upgrade (see Decisions) |
| A2-F4 | Review 2 | QA tooling | `sync-v2-checks.mjs` prints PASS for X23, A19 and A15 when run without `--old`, though they did nothing. | Review 2 fixer | open (fixer running) |
| U-reimburse-phones | User | iPhone and Android Reimburse sheets | Same as U-reimburse: the receiving account in a tinted card before the amount. | iPhone and Android agents | fixed: iPhone `2a3adc1f` (merged `d4f4617d`), Android `ee45e7cb` (merged `78fbccc2`); the account is an ordinary row with Date, From and Memo after the amount, as Pay card. Captures in `reports/release-2026-12/after/{ios,android}/reimburse-sheet-*.png` (before, after, partial with keypad, match, recorded, partly, dark, Arabic; iPad) |
| V-record-wait | Visual capture | Desktop loan actions | Record payment (and Payoff planner, Reconcile) are dropped silently while the budget's totals are worked out (`App.tsx` `loanActions.record`: `if (currentSummary) …`), though the loan payment dialog already opens inert and busy until they arrive. Reported as lasting until Budget is visited when a budget opens straight onto a loan register: not yet reproduced. | Desktop fixer (to assign) | open |
| V-ios-plural | Visual capture | iPhone text | Category delete reads "1 loans": `%lld loans` has no string catalog entry, so no English plural variants. | Visual-observations fixer | open |
| V-ios-month | Visual capture | iPhone category delete | The before/after table is headed "January" on 17 December: intended or a wrong month, to check against desktop and Android. | Visual-observations fixer | open |
| V-payoff-month | Visual capture | Loan quote | iPhone shows Paid off Mar 2029 on the reference seed; the reference capture (`6d88dc5d`) and desktop (`86e575a4`, possibly another budget) showed Feb 2029. Engine answer and every client to compare on one budget and date. | Visual-observations fixer | open |
| R4-F2 | Review 4 | Rules | A payee rule filled money in the person had marked Ready to Assign (3.6 "Manual choice"). | Lead | fixed in `a7ee38df` (tests in `review_area4.rs`) |

## UI references

See [ui-references.md](ui-references.md) once captured. Each surface records the platform, closest existing screen, reused component or style and the reference capture.

## Text inventories

One file per brief in [inventory/](inventory/), including an explicit empty result. The consolidated inventory is built from these and checked against the integrated diff before the Gemini handoff.

## Acceptance checks (92)

Statuses are **passed**, **failed**, **blocked** or **unexecuted**. Each row names the revision, platforms, command or steps and evidence.

| Check | Owner | Status | Revision | Platforms | Evidence / reason |
| --- | --- | --- | --- | --- | --- |
| A1 | 03a | passed | 62c6b80b (agent) | Rust, desktop, Android, iOS unit | Legacy budget loads, saves and calculates as before; shared fixture on all four. |
| A2 | 03a | passed | 7e3cf2a3 (agent) | Rust, Android and iOS UI models | Food $460, reserve $40, Coffee $40; child-only change leaves every figure (engine and phone budget models). |
| A3 | 03a | passed | 7e3cf2a3 (agent) | Rust, Android and iOS UI models | Food −15, credit overspending 15, reserve 50, only the parent warns; cash case moves next month's Unassigned by 15 (engine). |
| A4 | 08 | passed | fbf2d483 (agent) | Rust, services, desktop, Android, iOS | Rows, lines and selectors match `subcategories-expected.json`; breakdown on all three clients. |
| A5 | 03b | unexecuted | 7e3cf2a3 (agent) | Rust, desktop, Android, iOS | Engine passed; stale money back never reviewed on all clients. Legacy Choose, markers, cancel, undo and redo on screens pending. |
| A6 | 03b | passed | 574db9b2 (agent) | Rust, desktop, Android, iOS | Ties go to the first child; category shares match the legacy split. |
| A7 | 08 | unexecuted | fbf2d483 (agent) | Rust, desktop | Two equal lines under two parents select only their own (desktop test); phone parts not separately tested. |
| A8 | 03a | passed | e0ce64f1 (agent) | Rust, desktop UI, Android and iOS helpers | Rename/archive/restore keep the ID; no new pick of an archived child. |
| A9 | 08 | passed | fbf2d483 (agent) | Rust, desktop | Refund-only month −2000 / `-20.00`; net-zero rows kept; excluded parent gives header only. |
| A10 | 03a/03b | passed | 7e3cf2a3 (agent) | Rust, desktop, Android, iOS unit | Clear, change parent and hide on all clients (03a integration); delete with replacement and undo (03b). No stale or crossed pairs. |
| A11 | 01 | passed | 35506086 | Rust, services, sync-v2-checks.mjs (protocol 2, local Worker, macOS) | Engine and protocol 1 (01); harness adds protocol 2 with a third device. Note display on each app: visual review. |
| A12 | 01 | unexecuted | ebe1ed2f (agent) | Rust | Merge side passed; import match parts with 04. |
| A13 | 03b | unexecuted | 574db9b2 (agent) | Rust, desktop, iOS | Preview count equals what Apply changes; Android compiled, not run against the engine. |
| A14 | 03b/03a | passed | 7e3cf2a3 (agent) | Rust, desktop setup, Android, iOS unit | No silent unused delete (plans, definitions, defaults, setup); hide keeps every pair and path on all clients. |
| A15 | 01 | unexecuted | 35506086 | Rust, services, sync-v2-checks.mjs (protocol 2, local Worker, macOS), release-tag build 6353eee2 | Older build refused the upgraded budget in both orders. Orphan repair has no action yet. |
| A16 | 03a | unexecuted | e0ce64f1 (agent) | Rust, desktop UI, phone helpers | Label-only change and split identity after collapse passed; resizing unexecuted. |
| A17 | 04 | passed | 051f3a42 (agent) | Rust, Android unit | An explicit rule's child fills only an added row's empty line (file, SimpleFIN, IBKR, manual); reviewed choices saved exactly. |
| A18 | 04 | passed | 051f3a42 (agent) | Rust, client unit | Bank categories never become a category or child (Danske, Boursorama); refunds by agreed child only. |
| A19 | 01 | unexecuted | 35506086 | Rust, services, sync-v2-checks.mjs (protocol 2, local Worker, macOS) | Schema-2 control reproduces the old loss; upgraded budget refused to the older build. Clearing an incompatible child when a rule moves (each app's rule form) not run. |
| A20 | 03a | passed | e0ce64f1 (agent) | Rust, desktop, Android, iOS | Label-only schedule edit persists after restart and posts once; proposals. |
| A21 | 03a/08 | unexecuted | 7e3cf2a3 (agent) | desktop, Android, iOS unit | Register scope, recomputed filter and rename without stale choices on every client; report → register → editor → Back on devices pending. |
| A22 | 09 | passed | b22788d6 (agent) | Rust, iOS (store and engine), Android (stand-in engine) | The usual uses only the explicit active pair; archived falls back to the parent; Quick add stays category-only. |
| A23 | 03b | passed | 574db9b2 (agent) | Rust, iOS (FFI), desktop (mock) | 98 → 100 lines with both children; 99 → reduced-detail preview; refusal without consent. |
| A24 | 08 | passed | fbf2d483 (agent) | Rust, desktop | Zero split, equal purchase/refund, excluded accounts/parent; no read for a category without children. |
| A25 | 08 | passed | fbf2d483 (agent) | Rust | JPY, formula-like names protected, duplicate names numbered, `-50.00`. |
| A26 | 03a | passed | e0ce64f1 (agent) | Rust, desktop, Android, iOS | Crossed pair refused, stale choice cleared, proposals can't set a label. |
| A27 | 03b | passed | 35506086 | Rust, desktop (mock), iOS (FFI), sync-v2-checks.mjs (protocol 2, local Worker, macOS) | Same figures after sync on the other device. Opt-in conversion in the harness not run (03b merged after it was written). |
| A28 | 03b | unexecuted | 6948e746 | Rust, services (protocol 1), desktop, Android, iOS | Engine, protocol-1 merge, cancel/undo/redo in the store passed; stale delete keys refused on all clients. Protocol 2 scenario and on-screen cancel/redo pending. |
| A29 | 01 | passed | 6948e746 | Rust, services, sync-v2-checks.mjs (protocol 2, local Worker, macOS) | Payees and rules merge through 03b's pair contract (`merge_pair`/`take_pair`/`surviving`); never a crossed pair; `--only A29` PASS at 6948e746. |
| A30 | 03b | unexecuted | 574db9b2 (agent) | Rust, desktop, iOS | Stale and missing consent refused; Android and Tauri compiled, not driven. |
| A31 | 04 | unexecuted | 051f3a42 (agent) | Android unit | Restore, sort, regroup, partial submit and the picker choice passed; device run pending. |
| A32 | 08 | passed | fbf2d483 (agent) | Rust, desktop, Android, iOS (code level) | Category/payee/day details carry the path on all three clients. |
| A33 | 08 | passed | fbf2d483 (agent) | services, MCP | Setup, report search and payee history give the A4 figures; MCP over JSON-RPC. |
| A34 | 08 | passed | fbf2d483 (agent) | services, MCP | Malformed and denied scopes refused without naming a label. |
| A35 | 01 | unexecuted | 6948e746 | Rust, services, sync-v2-checks.mjs (protocol 2, local Worker, macOS) | Restorable copy first; coverage answer keeps the cloud's version once in Backups (protocol 1); A35 label part PASS. Restore through the Backups screen and protocol 2 coverage pending. |
| A36 | 03a | passed | 62c6b80b (agent) | Rust | IDs allocated, checked and retried without duplicates; readable older IDs load. |
| C01 | 02 | passed | b68210d6 (agent) | Rust, desktop, Android, iOS unit | Shared fixture `shared/fixtures/accounts.json` c01 on all four. |
| C02 | 02 | unexecuted | b68210d6 (agent) | Rust, desktop, iOS; Android helper only | Rust, desktop and iOS parts passed (300/−300/0/credit on create and setup). Android form tests and sign-preview capture unexecuted. |
| C03 | 02 | unexecuted | b68210d6 (agent) | Rust, desktop, iOS; Android helper only | Rust, desktop and iOS parts passed (zero income, 300 reserve used, stale source refused). Android sheet unexecuted. |
| C04 | 02 | passed | b68210d6 (agent) | Rust, desktop, Android, iOS unit | Within-section moves, cross-section refused. YNAB refresh order unexecuted. |
| C05 | 02 | unexecuted | b68210d6 (agent) | Rust, desktop, iOS | Rename + clear limit in one patch and undo passed. Competing-name sync review: 01 wave 2a. |
| C06 | 02 | passed | b68210d6 (agent) | Rust, desktop, Android, iOS unit | iOS loan entry fixed. |
| L01 | 06 | unexecuted | ced7ade5 | Rust, desktop, Android, iOS unit | Engine and client parts passed: every entry point opens one plan form on the same quote (fixture minimum and missed period; iOS, Android, desktop wording tests). Cross-device walkthrough (restart, sync, widgets) pending. |
| L02 | 05 | unexecuted | a428aa3a | Rust, desktop, Android, iOS unit | Engine passed, now including a missed period estimated from today (fixture case "Missed period…", 06 `ca80f0cf`) and a paid-off quote with no next installment or suggested payment. Clients show the smaller final payment, missed months and repairs (tests). On-screen walkthrough pending (visual review). |
| L03 | 05 | unexecuted | a428aa3a | Rust, desktop, Android, iOS unit | Engine passed. Explicit allocation at entry: after the month's installment is paid, Record payment offers "The next installment, due {date}", otherwise extra principal (06 §2.2, all clients, tests). Rematch/dated-ahead passed. Screens pending (visual review). |
| L04 | 05 | unexecuted | ced7ade5 | Rust, desktop, Android, iOS unit | Engine passed ($11,610 gross vs split); payment-lines sheet and lender's statement split on all clients (tests). Synced backdated case and second-sync convergence pending (with X13). |
| L05 | 07 | passed | bf4ea282 (agent) | Rust; client figures unit-tested | 500 limit covers 150 + 350 minimums and leaves the 100 extra; card target case. |
| L06 | 07 | passed | bf4ea282 (agent) | Rust, desktop, Android, iOS | Deficit, then minimums by due date, extras last; 450/500 case. |
| L07 | 05 | unexecuted | ced7ade5 | Rust, desktop, Android, iOS unit | Engine passed; review payment lines from the register on all clients; 03a split editors refuse a loan payment and point to it. Split, unsplit and convert on screens pending. |
| L08 | 01 | unexecuted | 1c45906d (agent) | Rust, services | Engine passed; clients hide Open for `updateRequired` (code); no newer file opened on a client. |
| L09 | 01 | unexecuted | 6948e746 | Rust, services | Engine and protocol-1 parts passed; YNAB orphaned-subcategory repair one choice (Keep/Delete, schema stays 3). Each client's display of that choice and adopt/undo/restore on a second device pending. |
| L10 | 05 | unexecuted | a428aa3a | Rust, desktop, Android, iOS unit | Engine passed; waivers (part or whole, restore), estimate removal with waiver, and answers for every repair (`loanRepairChoices`, `loanKeepCoverage`) on all clients (06 wave 2 tests). On-screen pending (visual review). |
| L11 | 05/07 | unexecuted | 35506086 | Tauri performance tests | 50,611 transactions, 5 loans: month 45–48 ms, Quick assign 248–272 ms, loan read 42–44 ms, register edit 151–168 ms (all within bounds). Screen readers, RTL money, plurals, hidden balances pending. |
| L12 | 06 | unexecuted | ced7ade5 | Rust, desktop, Android, iOS unit | Shared funding names every member; comparison order, ties, single debt, dated rates, fees and short limit (tests); redirection only through the plan form's review. Detach, undo and source close/reopen on screens pending. |
| X01 | 01 | passed | 35506086 | Rust, services, iOS, sync-v2-checks.mjs (protocol 2, local Worker, macOS) | One upgrade and one verified backup in three orders; refusal or failed backup leaves 2/3; undo keeps the format. Dialog wording: visual review. |
| X02 | 01 | unexecuted | 35506086 | Rust, services, sync-v2-checks.mjs (protocol 2, local Worker, macOS), release-tag build | Protocol 2 refusals and protocol 1 move passed; older-build Keep local, joining later, open SQLite connection and pending receipt not run. |
| X03 | 01 | passed | 6948e746 | Rust, services, sync-v2-checks.mjs (protocol 2, local Worker, macOS) | Three devices (plan and charge, subcategories, bank clearing) survive with one charge; waiver vs payment, two waivers and two schedules for one due period are one reviewed choice; `--only X03` PASS at 6948e746. |
| X04 | 03b | unexecuted | 574db9b2 (agent) | Rust | Loan disposition choice passed; saved-view repair and F05 prompt unexecuted. |
| X05 | 04/05 | unexecuted | 051f3a42 (agent) | Rust | $300 due (200 required + 100 voluntary), one charge, weak match waits. The SMS review is modelled as a second import source; no SMS-specific run. |
| X06 | 07/09 | unexecuted | b22788d6 (agent) | Rust, iOS (engine) | Widget, reservations, Forecast due now and effective target agree. "Opens the correct occurrence" GUI step pending. |
| X07 | 10 | unexecuted | b8201034 (agent) | desktop, Android, iOS (code/unit) | Launch, resume, register drill, sync recovery, exports, loan chart passed in tests; new screens from other briefs and real VoiceOver/TalkBack pending. |
| X08 | 05 | unexecuted | b7d12107 (agent) | Rust | Engine part passed; client and sync parts with 03a/01. |
| X09 | 09/08 | unexecuted | 1dc77e4c (agent) | desktop, Android, iOS unit | Saved-view part passed (08); travel, check-in and widget parts pending (09). |
| X10 | 01 | unexecuted | ebe1ed2f (agent) | Rust, desktop, Android, iOS suites | Existing suites unchanged on every merge; older published builds not run. |
| X11 | 08 | unexecuted | 7e3cf2a3 (agent) | desktop, Android, iOS unit | Pinned month drills to that month and the child register on phones; Android state restoration and device Back pending. |
| X12 | 08 | unexecuted | fbf2d483 (agent) | desktop | Loan row opens its register; cards and Holdings unchanged. Mobile rows: 06. |
| X13 | 01/05 | passed | 174ae0a4 | Rust, services, sync-v2-checks.mjs (protocol 2, local Worker, macOS) | Part payment retried once is one payment; residual posts under the canonical ID with one charge; a full posting raced against a part payment keeps both, one charge, converges (`x13_…` both orders, protocol 1). Late scheduled extras after a gap are reviewed (A3-2, `review_area3::a3_2_…`). Engine cases for 350/450 schedules, skip, reversal, undo, rematch and Fresh Start in `loan-writes.json`. `--only X13,X03,X21,X18,A11,A27` all PASS at `174ae0a4`. |
| X14 | 05/07 | passed | bf4ea282 (agent) | Rust fixture; Android and iOS read it | 600 / 600 / 700 / 600 across variants (engine less the 200 carry). |
| X15 | 07 | unexecuted | bf4ea282 (agent) | Rust | Today equals the ledger; each open item once. Automatic posting and bank-link confirmation not driven. |
| X16 | 04 | passed | 13468853 (agent) | Rust, desktop, Android, iOS unit | Suggestions need evidence, never amount alone; untouched choice resent only. |
| X17 | 09 | passed | b22788d6 (agent) | Rust, iOS (engine), Android (snapshot keys) | Funding, counts and 3/7/14 warnings on Dec 30; unknown never crowds out a shortfall; wave-1 cache parts still pass. |
| X18 | 01 | passed | 6948e746 | services, desktop, Android, iOS, sync-v2-checks.mjs (protocol 2, local Worker, macOS) | Delete, Undo and Redo each need approval; stale approval refused; Redo after a protected Undo on both phones (Android `EditReviewTest…`, iOS `EditReviewStoreTests…`); cross-device X18 PASS. On-screen review carried to the visual review. |
| X19 | 01 | unexecuted | 35506086 | Rust, services, sync-v2-checks.mjs (protocol 2, local Worker, macOS) | Protocols 1 and 2 passed (one choice, base links restored, confirmed member kept). Cancel in the review and the follow-up share edit wait on 06 screens. |
| X20 | 02 | passed | b68210d6 (agent) | Rust, desktop, Android, iOS unit | Type survives Fresh Start; screen capture unexecuted. |
| X21 | 05 | passed | 35506086 | Rust, services, sync-v2-checks.mjs (protocol 2, local Worker, macOS) | Engine (05), imports in both orders (04), waiver through retry and sync, two Fresh Starts keep 1,166,000 owed; planless fix stays 2/3. |
| X22 | 05 | unexecuted | a428aa3a | Rust, desktop, Android, iOS unit | Engine passed; next-installment question inside seven days, explicit early allocation outside it (06 §2.2), dated-ahead rule on all clients (tests). Midnight rollover on screen pending (visual review). |
| X23 | 01 | passed | 35506086 | Rust, services, desktop, Android, iOS, sync-v2-checks.mjs (protocol 2, local Worker, macOS) | Older build keeps F11-only budget editable; Later changes nothing; adopted budget refused to the older build with UPDATE_REQUIRED. |
| B01 | 03a | passed | a34aead3 (agent) | Rust, desktop (incl. UI tests), Android, iOS (shared scenarios) | 24 shared payee-choice scenarios on every client; desktop pointer/keyboard/blur/Save & add another. Phone screens not driven. |
| B02 | 07 | passed | bf4ea282 (agent) | Rust, desktop, Android, iOS (shared fixture) | Due now counted once on the first future day; today equals the ledger. |
| B03 | 04 | passed | 13468853 (agent) | Rust, desktop, Android, iOS unit | 210/120 balance example, no second debit on retry, single-candidate assertions. Visual pending. |
| B04 | 03a | passed | a34aead3 (agent) | Rust, desktop (incl. UI tests), Android, iOS (shared scenarios) | Same scenarios; row-to-form hand-off on desktop. Phone screens not driven. |
| B05 | 02 | passed | b68210d6 (agent) | Rust, desktop, Android, iOS unit | 17 fixture contexts. |
| B06 | 07 | passed | 4fb86624 (agent) | Rust, desktop, iOS, Android unit | `forecast_treatment::tests` rename/choices/deltas/reset; Automatic keeps the savings-group heuristic; reason text tests on three clients. Device capture unexecuted. |
| B07 | 09 | passed | b22788d6 (agent) | Rust, iOS (engine), Android (same keys) | Dec 30 → Jan 1 known, partial and unknown cases on the shared reservations. |
| B08 | 09 | passed | 7f6faf8b (agent) | Rust, iOS, Android unit | Rust 90 SAR Dec 18 case; iOS/Android decoding tests. Device rendering not checked. |
| F05 | 01 | passed | 1c45906d (agent) | Rust, services, desktop, Android, iOS (automated) | Engine (300/90 → 112) and clients: switch asks to upgrade, Later keeps schema 2, review approves/declines. Device and visual unexecuted. |
| F07 | 08 | passed | 1dc77e4c (agent) | desktop, Android JVM, iOS XCTest | `savedViews.test.tsx` 12/12, `SavedViewsTest` 13/13, `SavedViewsTests` 13/13. Device runs unexecuted. |
| F08 | 07 | passed | bf4ea282 (agent) | Rust, desktop, iOS, Android | Wave 1 cases plus the loan repeat (linked loans in Limited Underfunded; preview refused after midnight). |
| F11 | 07 | passed | 4fb86624 (agent) | Rust, desktop, iOS, Android unit | 11 Rust tests (history 0–3 months, typed total, schedules, weekly math, ineligible kinds, merge); F11 alone keeps schema 2 (01 X01 test). Device capture unexecuted. |
| F16 | 10 | passed | b8201034 (agent) | desktop, Android, iOS unit/component | Setting is device-only, never in budget/sync/assistant; masks, reveal scopes, covers, copy/export confirm. Screen readers and app-switcher previews unexecuted. |
| F18 | 09 | passed | 7f6faf8b (agent) | iOS, Android unit | Next-occurrence math, DST, TZ, single request. Delivery on device unexecuted. |
| F19 | 09 | passed | 7f6faf8b (agent) | Rust, iOS, Android unit | 3/7/14 boundaries, invalid values refused. |
