# Search UrBudget · Matcher report

Request 57 · Matcher area: the shared matcher, the register reads, the desktop register and saved views · Branch `worktree-agent-ac2b6634359dfe8e3` · [Register contract](../register-contract.md) · [Engine contract](../contract.md) · [English inventory](../../../archive/2026-12-17-search-review/inventory/matcher.md)

Every timing below says where it ran: host (the Mac: Apple M4 Pro, 14 cores of which 10 are performance cores, shared with other agents; Node 24.14.1), host JVM, simulator or jsdom. Nothing here ran on a phone.

## What was built

| Platform | What | Where |
| --- | --- | --- |
| Rust core | The matcher. **Query**: words in any order, quoted phrases, prefixes (`payee:`, `category:`/`cat:`, `account:`/`acct:`, `memo:`, `amount:`/`amt:`, `is:`/`flag:`/`status:`), unknown prefixes stay text. **Folding**: NFKD, marks dropped, Arabic letter variants and Arabic-Indic digits, ß, dotless i, ł. **Amounts**: in the budget's format (Arabic-Indic digits, `٫`, `٬`, Unicode minus, full width, whole-unit currencies such as VND), integer hundredths, by magnitude, receipt or split scope, strict `>`/`<`, inclusive `>=`/`<=`/`≥`/`≤`, and Between. **Terms**: payee contains or is, memo, account, category with a subcategory selector, status, flag, approval, needs a category (`ledger::needs_category`), kinds (split, transfer, inflow, outflow), date presets and ranges. **Sides**: each account's side of a receipt; a whole transfer's receiving side; split legs reaching an account as per-leg sides with their own memo, flag and status. One line holds an open group's conditions together. **Index**: one per budget revision, queried per keystroke; answers with ids, matched line keys, counts and receiving rows, schedules included. | `crates/urbudget-core/src/search/{query,normalize,matcher,register}.rs` |
| Rust core | Register reads: `RegisterReads` keeps the 4 most recently used indexes by handle | `search/register.rs` |
| Phones (Rust services) | `register_prepare {expectedToken?}`, `register_query`, `register_release` on `Runtime::dispatch`'s independent branch, never behind the commands queue. No FFI change: the existing dispatch carries them. | `crates/urbudget-services/src/runtime.rs` |
| Desktop (Tauri) | The same three commands. Prepare reads the window's draft (`snapshot_draft`, through the bridge queue); query and release are direct invocations outside it. | `desktop/src-tauri/src/lib.rs`, `desktop/src/bridge.ts`, `desktop/src/registerReads.ts` |
| Desktop | The register on the matcher (`useRegisterMatch`). It keeps its own rows, order, account scope and shortcuts; membership and matched lines are the matcher's. Strict `>`/`<` in the search bar, with new labels; a payee picked from suggestions is that payee exactly, typed words are "contains"; split-amount and kind chips. Search's handoff entry point: `openRegisterHandoff({kind: "focus"|"query", args})` (focus: inspection without selection; query: a temporary view, ids win). The four filter states (missing, loading, empty, stale). | `desktop/src/{Register,RegisterToolbar,search,useRegisterMatch,registerHandoff}.ts(x)` |
| Desktop | Saved views schema 2: the list stays version 1; schema 1 read as a query and never rewritten until changed; schema 2 written with sorted keys and unknown fields kept; newer schemas listed and kept. | `desktop/src/savedViews.ts`, `SavedViewsButton.tsx` |
| Test data | The 50,000-transaction search workload (`test_support::search_workload`), typing benchmarks on every client, the shared register cases, the saved views bytes | `shared/fixtures/search-register.json`, `shared/fixtures/saved-views-v2.json` |

The phones' registers and saved views belong to the iOS and Android search agents, on these contracts.

## Published contracts

All in [register-contract.md](../register-contract.md):

| Contract | Section | First commit | Current |
| --- | --- | --- | --- |
| `openRegisterHandoff` and its rules (ids win, explicit `[]` is empty, focus never selects), filter states, Save view refusal | 1 | `a992b6b9` | `7e1cd8e8` (ids rule), `ad962d95` (needs-category note, desktop as built) |
| Query wire form `{text, terms, dates?}`, every term's fields, presets, sides and lines | 2 | `a992b6b9` | `ad962d95` (the categorization row) |
| Register reads: `register_prepare`, `register_query`, `register_release`, the reply (`members` base64 bitset, least significant bit first; `lines`), errors, handles | 3 | `a992b6b9` | `7dd64740` (built) |
| Saved views schema 2, its bytes, downgrade | 4 | `a992b6b9` | `81e2e038` (fixture, as built) |
| Shared register cases (55) | — | `7900d6ae` | `shared/fixtures/search-register.json` |
| Saved views bytes | — | `81e2e038` | `shared/fixtures/saved-views-v2.json` |

**Changed meaning after the phone agents started**: `ad962d95` made the `categorization` term `ledger::needs_category`'s line rule on any date, schedules included (the desktop chip's meaning, at the coordinator's direction). A Needs-a-category count's list adds `dates` through its day and leaves schedules out, which is exactly the engine's set.

## Files changed that other agents own

| File | Change |
| --- | --- |
| `crates/urbudget-services/src/runtime.rs` | `register` field; the three `register_` methods in the independent branch; one test |
| `desktop/src-tauri/src/lib.rs` | Three Tauri commands and `app.manage(RegisterReads::default())` |
| `desktop/src/bridge.ts` | `registerPrepare`, `registerQuery`, `registerRelease` |
| `desktop/src/testSetup.ts` | Installs the register reads' stand-in before each test |
| `crates/urbudget-core/src/search/mod.rs` | Registers `matcher`, `normalize`, `query`, `register` beside the engine's modules |
| `crates/urbudget-core/Cargo.toml`, `crates/Cargo.lock`, `desktop/src-tauri/Cargo.lock` | `icu_normalizer` 2.3 (`compiled_data` only); one line in each lockfile; `--locked` passes |
| `ios/UrBudget.xcodeproj/project.pbxproj` | Regenerated by XcodeGen for `RegisterTypingBenchTests.swift` (IDs churn as XcodeGen writes them); regenerated again after merging `dbc1f901` and `99e7f70f` (its conflict: lead/search's copy taken, then XcodeGen) |
| `ios/UrBudgetTests/RegisterTypingBenchTests.swift` | Mine (`cf7d3f94`); its keystrokes line was fixed in `16f453a3`, the same line the iOS agent's `b6d9f7e6` writes, so the two merge cleanly |
| `desktop/src/CurrencyDisplay.test.tsx` | Its comma-format search now gives the budget that format: the matcher reads amounts in the budget's own format (the app always configures the display from the budget) |
| `desktop/src/reports/Subcategories.test.tsx`, `desktop/src/search.test.tsx` | Their `compile` checks ported to the matcher's stand-in, same expectations |

## Checks

Environment for every desktop test: host, vitest 5.0.4 with jsdom, Node from `desktop/`. Rust: host, `cargo test --locked --offline`, dev profile unless stated.

### S01 · Shared matcher

| Input | Expected | Actual | Test | Command |
| --- | --- | --- | --- | --- |
| The README's ten register examples on `search-sample.json` (shared fixture budget) | Groceries + `soap` 0; `Market Maple` 3; `Elm counter` 1; `Checking` 5; `cafe` 1; `بقالة` 1; `72.40` 1 receipt, lines `mixed:0`, `mixed:1`; `٧٢٫٤٠` 1; `apples` 1, line `mixed:0` only; Savings 1 receipt, 2 receiving rows | As expected, every case | Rust `search::matcher::tests::the_shared_register_cases` (all 55 cases); desktop stand-in `registerQuery.test.ts` (same 55); desktop register `registerMatch.test.tsx` "S01 in the register: …" (ten cases typed into the real Register, counted as receipts on screen) | `cargo test --locked -p urbudget-core --lib search::`; `npx vitest run src/registerQuery.test.ts src/registerMatch.test.tsx` |
| Bounds at 72.40 | `>72.40` 0, `>=72.40` 1, `≥72.40` 1, `<72.40` 4, `<=72.40` 5 | As expected | Same three tests | Same |
| Split isolation | `apples` marks the grocery line only | `[true, false]` | `registerMatch.test.tsx` "S01: apples marks the grocery line only…" | Same |
| Zero hits | `xyz` and Groceries + `soap`: the empty state | "No transactions match these filters." | `registerMatch.test.tsx` (soap case) | Same |
| Deletions | A temporary view's ids that are gone are counted; a focused receipt that is gone says so | Status line | `registerMatch.test.tsx` "says so when search's transaction is no longer in the register" | Same |
| Whole-receipt export | Export under a filter or temporary view sends the listed receipts' ids | Export scope uses `anyFilter(filters) \|\| scope`; the export command exports whole receipts by id | Code path (`exportListed`); not separately tested here | — |
| Pagination | Desktop has none (a virtualized list) | — | — | — |
| At scale | On the 50,611-transaction workload, the desktop register lists exactly the engine's count for each of the 52 keystroke states | Equal in every run | `registerTyping.bench.test.tsx` warm-up pass (untimed assertion) | S05 command below |

Global Search and See all are the engine agent's (S07 onward); they call the same `register_query`.

### S02 · Transfers

| Input | Expected | Actual | Test |
| --- | --- | --- | --- |
| Savings register, no search | 1 receipt as 2 receiving rows; "1 transaction · 2 receiving rows" | As expected | `registerMatch.test.tsx` "S02: Savings lists one transaction…" |
| Savings, `Reserve` | Only the 30 leg; "1 transaction · 1 receiving row"; inflow 30 | As expected | Same |
| Savings, `Vault` | Only the 20 leg | As expected | Same; Rust and stand-in case "Savings · Vault" |
| Savings, blue + uncleared | Nothing (the blue leg is cleared, the red one uncleared) | 0 | Rust and stand-in case "Savings · blue · uncleared: nothing" |
| Account chip Savings from all accounts | One receipt, both legs, no receiving rows | As expected | Case "Account chip: the legs reach Savings" |
| Running balances, receiving legs edited and labelled independently | Unchanged behaviour | Pass | `Register.test.tsx` "running balances include hidden rows and split transfer incoming sides", "edits a transfer from the receiving account without flipping it"; `BankImport.test.tsx` "labels and submits receiving split legs independently" |

Clearing and reconciliation of legs were not changed by this work; their existing tests pass in the full suite.

### S03 · Saved views (desktop)

| Input | Expected | Actual | Test |
| --- | --- | --- | --- |
| `saved-views-v2.json` `views` (4) | Written byte for byte from unsorted keys; read back unchanged | Equal | `savedViewsSchema2.test.tsx` "writes each view of the shared fixture byte for byte…" |
| A schema 1 list | Read as `schema1.reads` (`>=`/`<=` kept, "all" as no dates); nothing written on read; saving another view leaves every schema 1 view's bytes; renaming one writes it as schema 2 with no `predicates` | Equal to `afterSave` and `renamed` | "reads schema 1 as a query…" |
| Schema 3 | Listed as "… (saved by a newer UrBudget)", no repair offered, bytes kept when the list is written | As expected | "lists a newer UrBudget's view…" |
| Downgrade | The earlier release's decoder lists all views, opens its own, asks to repair schema 2 without being able to rewrite it, keeps the schema 2 object when it writes; this release then reads it back with its strict bound | As expected | "downgrade round trip…" (decoder copied from `03a867fe` into `savedViewsBase.fixture.ts`) |
| Fixed and advancing dates, both account forms, repair, ids followed through renames | As before | Pass | `savedViews.test.tsx` (12 tests, moved to schema 2 fields) |
| Strict filters | `>`, `<`, split scope, kinds and exact payee are readable; fractional cents are not | As expected | `savedViews.test.tsx` "finds missing categories…" |

### S04 note · Needs a category

Not this area's check, but the matcher must keep the drill-down exact: `search::matcher::tests::a_count_opens_exactly_the_engines_set` and `registerQuery.test.ts` compare the chip through the day, without schedules, with every case of `shared/fixtures/needs-category.json`, as transaction ids and line keys. Both pass.

### S05 · Register performance

**Workload.** The budget is `test_support::search_workload`: the L11 budget with search text, 50,611 transactions, written once to `crates/target/search-workload/workload.json`. There are 52 keystroke states in 7 phrases ("Market Maple", "apples", "xyz-no-hit", "zephyr 0482", "café", "بقالة", "5.25"). Each phrase starts from an empty field. An untimed pass is followed by 3 timed passes, so each run has 156 samples.

**What's timed.**
- **Core** (host, release, `cargo run --release -p urbudget-core --example register_bench -- crates/target/search-workload/workload.json` from the repository root, with `URBUDGET_REGISTER_REPLIES` set to write the replies the desktop candidate reads): `register_prepare` once, then `register_query` for each keystroke, with the reply's JSON included.
- **Desktop** (jsdom, `registerTyping.bench.test.tsx`): from the search field's change event to React's commit (`act`), in the `Register` component on All accounts. The process's CPU time over the same span is recorded beside it. On a host shared by many agents, CPU time is the work itself, without the wait for a core.
  - The **base** is lead/search with the same bench file, using the earlier register's own filter.
  - The **candidate** is this branch. Its register reads are answered from the engine's replies, written by `register_bench` (`URBUDGET_SEARCH_REPLIES`). So the engine's time and the Tauri IPC are not in the desktop numbers.
  - On the candidate, the untimed pass checks that the register lists exactly the engine's count in each of the 52 states. It held in every run.

Command, from `desktop/`, alternating base and candidate in the same session: `URBUDGET_SEARCH_BENCH=1 URBUDGET_SEARCH_WORKLOAD=…/workload.json [URBUDGET_SEARCH_REPLIES=…/core-replies.json] URBUDGET_SEARCH_BENCH_OUT=… npx vitest run src/registerTyping.bench.test.tsx`. The result files are under `crates/target/search-workload/`, and they're deleted at cleanup.

**Core, host, release** (`register_bench`, 3 runs, load about 90, at `a92242fc`; the matcher is unchanged since):

| Run | Prepare | Prepare reply | Query p50 | Query p95 | Query max | Largest query reply |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | 84.6 ms | 614,281 bytes | 4.2 ms | 4.8 ms | 8.0 ms | 21,817 bytes |
| 2 | 89.8 ms | same | 4.3 ms | 4.9 ms | 5.4 ms | same |
| 3 | 87.2 ms | same | 4.4 ms | 6.2 ms | 10.2 ms | same |

**Desktop, jsdom, final set.** Base: lead/search `99e7f70f`. Candidate: `64588c41`. Five rounds, each base then candidate. The load is the 1-minute average at each run's start and end.

| Round | Base load | Base p50 / p95 (CPU p50 / p95) | Candidate load | Candidate p50 / p95 (CPU p50 / p95) |
| --- | --- | --- | --- | --- |
| 1 | 33 → 81 | 56.2 / 304.4 (48.2 / 168.6) | 81 → 69 | 21.0 / 73.8 (23.4 / 83.4) |
| 2 | 69 → 59 | 22.1 / 56.5 (25.2 / 57.0) | 59 → 52 | 27.1 / 87.5 (30.4 / 98.3) |
| 3 | 52 → 46 | 28.7 / 124.4 (33.5 / 131.1) | 46 → 42 | 26.0 / 77.5 (30.1 / 89.4) |
| 4 | 42 → 38 | 25.9 / 87.8 (30.2 / 97.5) | 38 → 34 | 22.3 / 69.6 (25.9 / 73.1) |
| 5 | 34 → 31 | 26.1 / 82.6 (29.1 / 85.7) | 31 → 30 | 23.3 / 57.0 (24.2 / 66.1) |
| **Median of runs** | | **26.1 / 87.8 (30.2 / 97.5)** | | **23.3 / 73.8 (25.9 / 83.4)** |

All times are milliseconds per keystroke.

- **Paired by round** (candidate ÷ base, median of 5): p50 0.89, p95 0.69, CPU p50 0.86.
- **Each state's best of 15 samples** (the least-contended reading):

| | p50 | p95 | Max |
| --- | --- | --- | --- |
| Base | 19.8 | 32.5 | 35.7 |
| Candidate | 17.2 | 28.6 | 33.2 |

- **First render** (median of runs): base 583 ms, candidate 515 ms.
- **The 34 states where both list the same receipts** (within 5%), medians of runs: base 26.9 / 60.7, candidate 23.8 / 73.8. The two sides' runs overlap here: base p95 per run was 320.6, 56.8, 122.9, 57.8, 60.7; candidate 73.8, 84.3, 77.5, 65.7, 52.7.

**What this says.** At the lowest load of the session, the desktop register on the shared matcher is no slower than the earlier register per keystroke, and its median p95 is lower. The comparison excludes the engine and the IPC: the engine adds about 4–6 ms per keystroke in the release core, and the IPC was not measured. Every edit prepares again, which takes about 85–90 ms and a 614 KB reply.

**A slowdown found and fixed.** Earlier sets showed each phrase's first keystroke 15–20 ms slower than the base at their best: going from no search to a search rebuilt every row's place in the index's ids. `64588c41` keeps the places per rows and prepared ids. Over the earlier sets, the best-of p95 went from 52.8 (base 43.2, set f) to 38.5 (base 41.6, set g), then 28.6 (base 32.5, final set).

**Earlier sets** (same method; listed for the record, because their load makes them weak evidence):

| Set | Trees | Rounds | Load | Base p50 / p95 | Candidate p50 / p95 | Best-of p95, base / candidate |
| --- | --- | --- | --- | --- | --- | --- |
| g | `99e7f70f` / `64588c41` | 5 | 46–176 | 40.1 / 255.6 | 45.5 / 243.8 | 41.6 / 38.5 |
| f | `99e7f70f` / `6806498f` | 5 | 98–439 | 45.8 / 232.1 | 244.3 / 532.9 | 43.2 / 52.8 |
| m | `dbc1f901` / `a92242fc` | 5 | 33 at the start, then 319–952 | 541 / 1,026 | 335 / 1,069 | 242 / 88 |
| k | `dbc1f901` / `a92242fc` | 4 | up to 680 | 160 / 407 | 104 / 556 | 34.1 / 53.2 |
| c | `dbc1f901` / bitset by id | 5 | 41–173 | 27.1 / 82.5 | 30.6 / 92.5 | — |
| r | `dbc1f901` / bitset by id | 5 | up to 225 | 27.7 / 102.3 | 34.2 / 137.3 | — |

In set f, the candidate's CPU time per keystroke was 130–145 ms in three runs and 34–54 ms in the other two, at the same load; in set m the base's spread was similar (106–161 ms, against about 30 ms at low load). The same code giving both figures in one set points to the host's scheduling, not the code. The paired and best-of figures are less exposed to it.

**The two sides list different receipts in 18 of the 52 states.** Over the 52 states, the candidate lists 303,507 receipts and the base 273,007. In each of the 18, the candidate lists the engine's set, which follows the shared cases (S01). Examples:

| State | Base | Candidate | Why |
| --- | --- | --- | --- |
| "Market Ma" | 0 | 2,841 | Words match in any order and across fields |
| "Market Maple" | 0 | 717 | Same |
| "zephyr 0" | 0 | 1,023 | Same |
| "zephyr 0482" | 0 | 1 | Same |
| "بق", "بقالة" | 179 | 2,871 | Arabic letter forms fold together |
| "c" | 37,980 | 49,574 | Account names count; the earlier filter left them out |
| "5.2" | 504 | 544 | The shared amount rules (not broken down here) |

**Baselines from step 0**, before any register changed, at `cf7d3f94`; the load wasn't recorded:

| Client | Environment | p50 | p95 | First render |
| --- | --- | --- | --- | --- |
| Desktop, first version of the bench | jsdom | 83.1 ms | 579.1 ms | 23.7 s |
| Android `RegisterIndex.matching` | host JVM 21, through Gradle unit tests | 40.9 ms | 78.7 ms | 336 ms index |

The iOS baseline is the iOS agent's. Typing measured on a simulator, emulator or device belongs to the phone agents once their registers use these reads.

## Test counts

On the merged tree, `6806498f` (this branch with lead/search `99e7f70f`). The desktop lines were run again on `64588c41`, which changes only `Register.tsx`. The load averages are macOS's 1-minute figures at the start and end of each run. Many agents shared the 14-core host, and the restart at 19:58 was followed by load in the hundreds.

| Suite | Environment | Command | Result | Time, load |
| --- | --- | --- | --- | --- |
| Rust core and services | host, dev profile | `cargo test --locked --offline --no-fail-fast -p urbudget-core -p urbudget-services` (from `crates/`) | 1,477 passed, 2 failed, 3 ignored. The 2 failures are the expected `i18n::tests::every_message…` and `search::intents::tests::every_locale_has_phrases_for_every_intent` | 20:36:32–20:41:05 with the build; load 291 → 259 |
| Rust matcher (from the line above) | host, dev profile | Same run | `search::{matcher,normalize,query,register}`: 15 passed (the 55 shared register cases are one test). All `search::` modules: 27 passed, plus the expected locale failure | — |
| Services register reads (from the line above) | host, dev profile | Same run | `runtime::tests::register_reads_are_independent_of_the_commands_queue` passed | — |
| Desktop | host, vitest 5.0.4 jsdom | `npx vitest run` (from `desktop/`) | `64588c41`: 1,532 passed, 13 failed, 1 skipped. The 13 are `catalog.test.ts`, as expected; the skip is the typing bench, which runs only with `URBUDGET_SEARCH_BENCH=1`. `6806498f`: the same counts | `64588c41`: 28.8 s, load 250 → 189. `6806498f`: 68.8 s, load 290 → 308 |
| Desktop types | host | `npx tsc --noEmit -p tsconfig.json` | Clean on `6806498f` and `64588c41` | — |
| Tauri | host, dev profile | `cargo check --locked` (from `desktop/src-tauri/`) | Clean: one existing warning (`StoreInstallStatus`) | 1 m 05 s; load 194 → 176 |
| Tauri performance | host, dev profile | `cargo test --locked --test performance -- --include-ignored --nocapture --test-threads=1` | 4 passed: the accounting invariant on generated budgets, and the three timed benchmarks (`synthetic_engine_and_report_performance`, `labeled_budget_performance`, `l11_fifty_thousand_transactions_with_loans`) with their parity and invariant assertions | 247 s; load 176 → 343, up to 599 between. Their timings under this load aren't comparable to earlier runs, so they aren't quoted |
| iOS test target | host, Xcode, generic iOS Simulator | `xcodebuild build-for-testing -project ios/UrBudget.xcodeproj -scheme UrBudget -destination "generic/platform=iOS Simulator"` | TEST BUILD SUCCEEDED (compiled only, not run) | 20:43:04–20:55:54; load 201 → 440 |

**Before the merge**, on `a92242fc`, the desktop suite gave 1,499 passed with the same 13 expected failures, and `cargo check` in `desktop/src-tauri` was clean.

**This area's desktop files** (counted in the desktop line above): `registerQuery.test.ts` (70, the stand-in matcher on the shared cases and the needs-category fixture), `registerMatch.test.tsx` (23), `Register.test.tsx` (51), `savedViewsSchema2.test.tsx` (4), `savedViews.test.tsx`.

No phone suite was run on this branch's final tree; the phone registers are the iOS and Android agents'. The Android baseline in S05 ran on the host JVM, through Gradle's unit tests.

## Release note draft

> **Search: “more than” now means more than.** In the transactions search, `>50` now finds amounts over 50, not 50 itself; `<50` finds amounts under 50. To include the amount, type `>=50` or `<=50` (or `≥`, `≤`). Saved views keep the bounds they were saved with.

## Left and defects

**Not done in this area:**

- **Phone registers and saved views** are the iOS and Android search agents'. They move onto `register_prepare`/`register_query` and the schema 2 bytes on these contracts. Until they do, each phone's own `RegisterIndex` filters its register and can answer differently from desktop (not compared here).
- **Desktop typing through the real Tauri IPC was not measured.** The desktop S05 candidate reads the engine's precomputed replies, so it measures the register, not the bridge. The engine's own time per keystroke was measured separately (core numbers in S05). The IPC cost of a ~22 KB reply per keystroke is untimed.
- **Typing while a save or edit lands was not measured.** Every edit changes the budget, so the register prepares again: about 85–90 ms in the release core, plus a 614 KB reply carrying every id on the 50,611-transaction workload, then one query. That reply size grows with the budget.
- **Export from a filtered register** sends the listed receipts' ids (`exportListed`). That path is covered only by the existing export tests, with no new test here.
- **The shared fixture's generator is gone.** `shared/fixtures/saved-views-v2.json` was written by a script in `/tmp`, which the restart cleared. The fixture is committed, and its test checks every byte, so a hand edit that breaks it fails. Regenerating it would need a new script.

**Behaviour changes and defects:**

- **"Reimbursed" and "Reimbursement" can no longer be found in the register search.** The earlier desktop register added those two words to a row's searchable text when the row had money back, or paid something back. The shared matcher searches payee, memo, date, accounts, categories and amounts, and nothing derived. Whether to bring them back, as an `is:` kind on every platform, is a product decision. It isn't made here. *Decided 17 December: the owner brought both words back on every platform, as derived terms of a receipt in the shared matcher (register contract, section 2, "Money back"; strings in [inventory/reimbursed.md](../../../archive/2026-12-17-search-review/inventory/reimbursed.md)).*
- **The plain Needs-a-category chip finds future-dated entries and schedules.** This is the chip's meaning at the coordinator's direction. Only a count's list (`needsCategoryOn`) limits it to the day and leaves schedules out.
- **The desktop now lists more matches than before on some searches**, and these are corrections: multi-word text across fields ("Market Ma…", "zephyr 0…"), and Arabic folding ("بق…"). The counts are under S05.
- **Translations are pending.** The new English strings are in [inventory/matcher.md](../../../archive/2026-12-17-search-review/inventory/matcher.md). Until Gemini translates them, `catalog.test.ts` (13), Rust `i18n::tests::every_message…` and `search::intents::tests::every_locale_has_phrases_for_every_intent` fail, as expected.
- **One existing warning:** `cargo check` in `desktop/src-tauri` warns that `StoreInstallStatus` is never constructed. It isn't from this work: the diff doesn't touch it.
