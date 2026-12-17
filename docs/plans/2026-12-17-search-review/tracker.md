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
| Shared reads and attention | Checkpoint 1 regressions (split transfer in check-in and guide, split card payment), `calculate_in` in the guide, one Needs-a-category read on every client, attention read and `ClientAttentionState` (S04) | `1d27db5b` | running | — | Paired arrears in `occurrences.rs` waits for December loan fixes. |
| Matcher, desktop register, saved views | Rust `ResolvedQuery` matcher, register read API, 50,000-transaction workload and register baselines, desktop register and strict bounds, saved views schema 2 on desktop (S01, S02, S03, S05) | `1d27db5b` | running | — | Phone registers and saved views go to a later agent on its API. |
| Search engine and session | Types, destination registry, index, intent catalog (English plus structure), ranking, answers, session service, Tauri and mobile reads (S07–S10, S13, S14, S15 engine parts) | `1d27db5b` | running; contract published at `4b4ab8d7` (`contract.md`, `search-destinations.json`) | — | Consumes the two contracts above. `every_locale_has_phrases_for_every_intent` fails by design until Gemini supplies 13 languages' phrases. |
| Desktop interface | Host and launchers, ⌘K/Ctrl+K, dialog and keyboard, routing for every desktop key with the route test, local fields, return paths, hide amounts and blur cover, captures for the visual reviewer (S06, S11–S14 desktop) | `2ba87f1d` + `4b4ab8d7` | running | — | Calls the matcher agent's register handoff entry point; doesn't edit the register. |
| iPhone and iPad | Search sheet and launchers, More root toolbar, compact Budget bar, iPad panel; iOS register on the shared matcher with exact focus and query scope; saved views schema 2 and downgrade; routing and route test; cover on app switch; captures (S01–S03, S05, S06, S11–S14 iOS) | `9f5be238` + `e4066515` + `7e1cd8e8` | running | — | Owns the iOS S05 comparison, alternating base and candidate on its own simulator with the matcher's bench. |
| Android phones, tablets and folds | Same for Android: last-slot magnifier, More sheet header, full-screen search, Back order, tablets and folds; Android register, saved views, routing (Bank messages; no bank names or Plan/YNAB export), recents cover; captures (S01–S03, S05, S06, S11–S14 Android) | `9f5be238` + `e4066515` + `7e1cd8e8` | running | — | Reruns the matcher's host-JVM register benchmark interleaved for S05. |

## Merge log

| Date | What | Conflicts and fixes | Tests |
| --- | --- | --- | --- |
| 2026-12-17 | December `6948e746` (storage and sync integration, review 4 fixes) into `lead/search` at `1538d8f3` | None | Same tree as the December run at `6948e746`: Rust 1,381, desktop 1,373, Tauri tests, Android 714 run, iOS 519 (expected translation failures only); sync checks X13, X03, A29, X21 PASS. Search agents merge it at their next sync. |
| 2026-12-17 | December `9381601d` (help and guide) into `lead/search` at `944d1f83` | None | Same tree as the December run at `14a097da`: Rust 1,388, desktop 1,374, Tauri check, Android 714 run, iOS 519 (expected translation failures only). The guide's Learn catalog grew; the engine's Learn source reads it. |
| 2026-12-17 | December `204314a9` (review 5 fixes, 06 wave 2, funding fixes, guide) into `lead/search` | None | Same tree as the December runs at `ba20075f`/`174ae0a4`: Rust 1,416 (3 expected), desktop 1,383 (catalog; one load timeout passing 12/12 alone), Tauri check, Android 726 run, iOS 525; sync checks X13, X03, X21, X18, A11, A27 PASS. Loan reads the engine's answers use (`loanSummary`, `loan_timeline`, `occurrences`) changed: waivers, repairs, capped last installment, missed period from today. |

## Decisions

| Date | Topic | Decision | Evidence |
| --- | --- | --- | --- |
| 2026-12-17 | Zero matches never widen | An answer's "see these transactions" destination carries its exact `transactionIds`, an explicit `[]` for none, and no filters. The register treats IDs as authoritative, with filters only narrowing within them, and reads no IDs, no text and no filters as an empty view. Raised by the matcher agent (`a992b6b9`); engine and register agents told. | Plan 5 "A safe handoff to Transactions" |
| 2026-12-17 | Module ownership in `search/` | The engine owns `search/mod.rs`, contract, registry, intents and index; the matcher's `query`, `normalize` and `matcher` modules register there after it merges `4b4ab8d7`. `search::text::fold` is the engine's adapter until it switches to `normalize`. | Lead |
| 2026-12-17 | Branching | Search is a release after December's, so it lives on `lead/search` and takes December fixes by merge. Nothing from search enters `lead/merge` until December is handed off. | Prompt "Start in the repository" step 2 |

## Checks S01–S15

Status per client: desktop (D), iPhone/iPad (I), Android (A), Rust (R). Values: passed, failed, blocked, unexecuted.

| ID | Owner | R | D | I | A | Depends on | Commit | Fixture | Commands | Device | Timings | Evidence | Open failures |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| S01 | matcher | unexecuted | unexecuted | unexecuted | unexecuted | — | — | search-sample.json | | | | | |
| S02 | matcher | unexecuted | unexecuted | unexecuted | unexecuted | S01 | — | search-sample.json | | | | | |
| S03 | matcher | unexecuted | unexecuted | unexecuted | unexecuted | S01 | — | README "Saved view probe" | | | | | |
| S04 | shared reads | unexecuted | unexecuted | unexecuted | unexecuted | — | — | README "Category count probe" | | | | | |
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
