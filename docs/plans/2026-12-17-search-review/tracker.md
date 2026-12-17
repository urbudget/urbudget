# Search UrBudget · Implementation tracker

[Plan](../2026-12-17-app-wide-search.md) · [Execution prompt](../2026-12-17-app-wide-search-opus-5.5-prompt.md) · [Review evidence](README.md) · [Synthetic budget](search-sample.json) · [December tracker](../2026-12-17-implementation/tracker.md)

## Baseline

- **Request:** 57, "Search all of UrBudget from any screen" (feature, `us`, status building), created 17 December 2026 at kickoff. No earlier search request existed (`list --view all --q search`, `--q find`).
- **Branch:** `lead/search` (worktree `.claude/worktrees/lead-search`), started at `1253d9bc`, the December integration commit the plan's final review used. The December candidate (`lead/merge`, `claude/release-2026-12-integration`) stays free of search. December fixes are merged into `lead/search` as they land and recorded in the merge log below.
- **December state at the start:** still active. Open December work at kickoff: 06 wave 2 (waivers, allocation, repairs, review 3 loan defects), funding review fixes (R1-01…04, A3-8), loan write boundary (A3-3, A3-4), storage and sync integration (X13, merge speed), help content, review 5, visual captures.
- **Baseline tests at `1253d9bc`** (the tree of `a7ee38df` plus tracker text): Rust core and services 1,367 passed; desktop vitest 1,373 passed; Tauri `cargo check` clean; Android 713 run; iOS 519 passed. Expected failures only: Rust `i18n::tests::every_message…`, desktop `catalog.test.ts` × 13, Android `StringResourcesTest` (translations are Gemini's).
- **Register typing latency at baseline:** measured by the matcher agent before it edits a register (S05).

## Assignments

| Agent | Scope | Base | Status | Merged at | Notes |
| --- | --- | --- | --- | --- | --- |
| Shared reads and attention | Checkpoint 1 regressions (split transfer in check-in and guide, split card payment), `calculate_in` in the guide, one Needs-a-category read on every client, attention read and `ClientAttentionState` (S04) | `1d27db5b` | done (`reports/shared-reads.md`) | `f58d360b` | Paired arrears in `occurrences.rs` (plan 4.8) moved to the engine agent. `practice.rs` `tasks` still reads the device month (open, minor). Release note line and one new Rust message (`inventory/shared-reads.md`) in its report. |
| Matcher, desktop register, saved views | Rust `ResolvedQuery` matcher, register read API, 50,000-transaction workload and register baselines, desktop register and strict bounds, saved views schema 2 on desktop (S01, S02, S03, S05) | `1d27db5b` | merge-ready at `6806498f` (lead/search `99e7f70f` plus the matcher): register commands, desktop register on the matcher, saved views schema 2; final S05, Tauri performance tests, iOS build-for-testing and report still to come | `4b3edada` | Phone registers and saved views go to a later agent on its API. |
| Search engine and session | Types, destination registry, index, intent catalog (English plus structure), ranking, answers, session service, Tauri and mobile reads (S07–S10, S13, S14, S15 engine parts) | `1d27db5b` | running; contract published at `4b4ab8d7` (`contract.md`, `search-destinations.json`) | — | Consumes the two contracts above. `every_locale_has_phrases_for_every_intent` fails by design until Gemini supplies 13 languages' phrases. |
| Desktop interface | Host and launchers, ⌘K/Ctrl+K, dialog and keyboard, routing for every desktop key with the route test, local fields, return paths, hide amounts and blur cover, captures for the visual reviewer (S06, S11–S14 desktop) | `2ba87f1d` + `4b4ab8d7` | done at `44dcef6e` (report `reports/desktop.md`): host, launchers, ⌘K/Ctrl+K dialog, routes for every desktop destination, attention groups from the shared read; on the test double until the engine's `search_*` Tauri commands land | `1d4c865a` | Calls the matcher agent's register handoff entry point; doesn't edit the register. |
| iPhone and iPad | Search sheet and launchers, More root toolbar, compact Budget bar, iPad panel; iOS register on the shared matcher with exact focus and query scope; saved views schema 2 and downgrade; routing and route test; cover on app switch; captures (S01–S03, S05, S06, S11–S14 iOS) | `9f5be238` + `e4066515` + `7e1cd8e8` | first pass done at `0cebf5fa` (report `reports/ios.md`): client, sheet, launchers, register scope, saved views schema 2 against the shared fixture; iOS 562 run, 561 passed, 1 skipped (bench); S05 no regression (p50 124.0 vs 123.8 ms); on the `-searchDouble` stand-in only. Now on the items not blocked on the engine (filter bar, attention groups, Search Learn, scroll to item, iPad panel); register move to the matcher after the engine and matcher land | not yet | Owns the iOS S05 comparison, alternating base and candidate on its own simulator with the matcher's bench. |
| Android phones, tablets and folds | Same for Android: last-slot magnifier, More sheet header, full-screen search, Back order, tablets and folds; Android register, saved views, routing (Bank messages; no bank names or Plan/YNAB export), recents cover; captures (S01–S03, S05, S06, S11–S14 Android) | `9f5be238` + `e4066515` + `7e1cd8e8` | running | — | Reruns the matcher's host-JVM register benchmark interleaved for S05. |

## Merge log

| Date | What | Conflicts and fixes | Tests |
| --- | --- | --- | --- |
| 2026-12-17 | December `6948e746` (storage and sync integration, review 4 fixes) into `lead/search` at `1538d8f3` | None | Same tree as the December run at `6948e746`: Rust 1,381, desktop 1,373, Tauri tests, Android 714 run, iOS 519 (expected translation failures only); sync checks X13, X03, A29, X21 PASS. Search agents merge it at their next sync. |
| 2026-12-17 | December `9381601d` (help and guide) into `lead/search` at `944d1f83` | None | Same tree as the December run at `14a097da`: Rust 1,388, desktop 1,374, Tauri check, Android 714 run, iOS 519 (expected translation failures only). The guide's Learn catalog grew; the engine's Learn source reads it. |
| 2026-12-17 | December `204314a9` (review 5 fixes, 06 wave 2, funding fixes, guide) into `lead/search` | None | Same tree as the December runs at `ba20075f`/`174ae0a4`: Rust 1,416 (3 expected), desktop 1,383 (catalog; one load timeout passing 12/12 alone), Tauri check, Android 726 run, iOS 525; sync checks X13, X03, X21, X18, A11, A27 PASS. Loan reads the engine's answers use (`loanSummary`, `loan_timeline`, `occurrences`) changed: waivers, repairs, capped last installment, missed period from today. |
| 2026-12-17 | December `787c093a` (desktop loan register crash `dcb6e80c`, A3-3/A3-4 loan write-boundary fixes `d752278c`, Reimburse dialog redesign `86e575a4`) into `lead/search` at `0cb439e0` | None | Same tree as the December run at `86e575a4`: Rust 1,424 (i18n expected; A3-3 and A3-4 pass), desktop 1,384 (catalog ×13), Tauri check and tests compile, Android 726 run (`StringResourcesTest`), iOS 525. A matched loan payment's amount edit is now refused on every write path. |
| 2026-12-17 | Shared reads and attention (`worktree-agent-a5614b1cb0736cedf`, 10 commits) at `f58d360b` | `commands.rs` auto-merged with A3-3's write checks | Rust 1,440 passed (i18n expected), tsc clean, desktop 1,397 passed (catalog ×13), Tauri check and tests clean. Phones not rerun here: nothing on the December side touched `ios/` or `android/`; the agent's runs at `97e5a747` were Android 727 (1 expected) and iOS 528. Phones run in full at the next search integration. |
| 2026-12-17 | Desktop interface (`worktree-agent-acb276aa1d1a59b3a` `44dcef6e`) into `lead/search` at `1d4c865a` | None | tsc clean. Full vitest at load average 300–800 just after the Mac's restart: 1,411 passed, 29 failed (13 catalog, 16 timeouts); the 10 files rerun serially: 175/182 with 7 different timeouts; the one non-timeout failure (BudgetPage guide card) passes alone on lead/search and lead/merge with a 60 s timeout. Full run at lower load pending. |
| 2026-12-17 | December `756834d7` (review 2 storage fixes A2-F1/F2/F4, the desktop posting loop V-record-wait, phone Reimburse sheets) into `lead/search` at `99e7f70f` | `desktop/src/App.tsx` auto-merged (search launchers beside the loan action changes) | tsc clean; full vitest (60 s timeout for the load): 1,434 passed, 13 failed (catalog only); Rust 1,461 passed, 2 failed (i18n and `every_locale_has_phrases_for_every_intent`, both until translation), 3 ignored. |
| 2026-12-17 | Matcher (`worktree-agent-ac2b6634359dfe8e3` `6806498f`, itself lead/search `99e7f70f` merged) into `lead/search` at `4b3edada` | None; the merged tree equals `6806498f` apart from this tracker | Matcher's runs on `6806498f`: Rust 1,477 passed, 2 failed (i18n, intents locales), 3 ignored; desktop 1,532 passed, 13 failed (catalog), 1 skipped (typing bench), tsc clean. Lead read the register read and its service commands (capped indexes, built outside the store lock, stale revision refused). S05 at load 319–952 not yet comparable. |

## Decisions

| Date | Topic | Decision | Evidence |
| --- | --- | --- | --- |
| 2026-12-17 | Zero matches never widen | An answer's "see these transactions" destination carries its exact `transactionIds`, an explicit `[]` for none, and no filters. The register treats IDs as authoritative, with filters only narrowing within them, and reads no IDs, no text and no filters as an empty view. Raised by the matcher agent (`a992b6b9`); engine and register agents told. | Plan 5 "A safe handoff to Transactions" |
| 2026-12-17 | Module ownership in `search/` | The engine owns `search/mod.rs`, contract, registry, intents and index; the matcher's `query`, `normalize` and `matcher` modules register there after it merges `4b4ab8d7`. `search::text::fold` is the engine's adapter until it switches to `normalize`. | Lead |
| 2026-12-17 | One attention state | At engine integration, `search::contract` re-exports `crate::attention::{Availability, ClientAttentionState, ClientGroup as ClientAttentionGroup, Kind as AttentionKind}` instead of its own copy (field for field the same, per the shared-reads agent), and `search_sources` calls `validate()`, so a malformed client summary is refused rather than read as all-clear. | `reports/shared-reads.md`; lead |
| 2026-12-17 | Branching | Search is a release after December's, so it lives on `lead/search` and takes December fixes by merge. Nothing from search enters `lead/merge` until December is handed off. | Prompt "Start in the repository" step 2 |

## Checks S01–S15

Status per client: desktop (D), iPhone/iPad (I), Android (A), Rust (R). Values: passed, failed, blocked, unexecuted.

| ID | Owner | R | D | I | A | Depends on | Commit | Fixture | Commands | Device | Timings | Evidence | Open failures |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| S01 | matcher | unexecuted | unexecuted | unexecuted | unexecuted | — | — | search-sample.json | | | | | |
| S02 | matcher | unexecuted | unexecuted | unexecuted | unexecuted | S01 | — | search-sample.json | | | | | |
| S03 | matcher | unexecuted | unexecuted | unexecuted | unexecuted | S01 | — | README "Saved view probe" | | | | | |
| S04 | shared reads | unexecuted | unexecuted | unexecuted | unexecuted | S07, S11 | `97e5a747` | README "Category count probe"; `shared/fixtures/needs-category.json` | `cargo test`, `npx vitest run`, `gradlew testDebugUnitTest`, `xcodebuild test` | host, iPhone 17 sim | — | `reports/shared-reads.md`: seven measured cases agree across shared read, check-in, widget, attention group and command; guide threshold separately; IDs, lines and budget-side account; every client's row rule marks exactly the fixture's set; Budget notices and register drill-downs | Search's own IDs in the comparison and "refresh a local notice while opening it" wait for the engine (S07) and each client's search UI; the desktop sidebar marks have no test |
| S05 | matcher | unexecuted | unexecuted | unexecuted | unexecuted | S01 | — | 50,000-transaction workload | | | | | |
| S06 | clients | — | unexecuted | unexecuted | unexecuted | S11 | — | | | | | | |
| S07 | engine | unexecuted | unexecuted | unexecuted | unexecuted | S01, S04 | — | search-sample.json | | | | | |
| S08 | engine | unexecuted | unexecuted | unexecuted | unexecuted | S01 | — | shared/fixtures/subcategories.json at schema 3 | | | | | |
| S09 | engine | unexecuted | unexecuted | unexecuted | unexecuted | December loan fixes | — | | | | | | |
| S10 | engine | unexecuted | unexecuted | unexecuted | unexecuted | S07 | — | | | | | | |
| S11 | clients | unexecuted | unexecuted | unexecuted | unexecuted | engine registry | — | | | | | | |
| S12 | clients | unexecuted | unexecuted | unexecuted | unexecuted | S11 | — | | | | | | |
| S13 | engine, clients | unexecuted | unexecuted | unexecuted | unexecuted | Gemini for 13 languages | — | | | | | | |
| S14 | engine, clients | unexecuted | unexecuted | unexecuted | unexecuted | S11 | — | | | | | | |
| S15 | engine | unexecuted | unexecuted | unexecuted | unexecuted | S05 | — | 50,000-transaction workload | | | | | |
