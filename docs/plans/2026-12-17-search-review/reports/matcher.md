# Search UrBudget · Matcher report

Request 57 · Matcher area: the shared matcher, the register reads, the desktop register and saved views · [Register contract](../register-contract.md) · [Engine contract](../contract.md)

Work in progress. Sections are filled in as the work lands.

## Register typing baselines (S05)

**Workload.** `urbudget_core::test_support::search_workload` (`cf7d3f94`): the L11 budget extended for search, 50,611 transactions, 24,394,993 bytes of JSON, sha256 `6b267b9c244955bdd6faeacec707682b2ece506e34b8d389b8b280a7b7c0537e`. It has loans, varied and unique payees, long memos, mixed scripts, incoming transfer legs and split-heavy receipts. Write it with `cargo run -p urbudget-core --features test-support --example search_workload -- crates/target/search-workload/workload.json` (about 11 minutes in the dev profile). Keystrokes: every prefix of `Market Maple`, `apples`, `xyz-no-hit`, `zephyr 0482`, `café`, `بقالة` and `5.25` (52 states). Each run does one warm-up pass, then three timed passes. p50 and p95 are taken over all timed keystrokes.

**Benchmarks**, opt-in on every client:

| Client | Test | What it times |
| --- | --- | --- |
| Desktop | `desktop/src/registerTyping.bench.test.tsx` (`URBUDGET_SEARCH_BENCH=1`) | A change to the search field through React's commit, Register component, vitest jsdom |
| Android | `RegisterTypingBenchTest.kt` (`URBUDGET_SEARCH_BENCH=1`, gradle `--no-daemon`) | `RegisterIndex.matching`, host JVM |
| iOS | `RegisterTypingBenchTests.swift` (`TEST_RUNNER_URBUDGET_SEARCH_BENCH=1`, `SWIFT_OPTIMIZATION_LEVEL=-O`) | `RegisterIndex.matching`, simulator |

**Context only.** These single runs were taken on 17 December 2026 at the base (`49e74997` tree, registers unchanged) on an Apple M4 Pro (14 cores) shared with eight other agents. Load averages were high and moving (65–190 during these runs, 600 and over later), so the absolute numbers won't compare with later runs. S05's comparison alternates base and candidate in one session (at least three rounds each, same keystrokes, data and build mode) and reports the medians of the runs' p50 and p95 with the load at the time.

| Client | Environment | Load average (1 min) | Index or first render | p50 | p95 | Max |
| --- | --- | --- | --- | ---: | ---: | ---: |
| Desktop | host, vitest jsdom numbers | 83–187 | first render 23,676 ms | 83.1 ms | 579.1 ms | 1,200.3 ms |
| Android | host JVM 21 numbers | 65–83 | index 335.7 ms | 40.9 ms | 78.7 ms | 86.4 ms |
| iOS | simulator | — | — | not run here | | |

Per phrase (p50 / p95, ms): desktop `Market Maple` 149.7 / 884.4, `apples` 312.3 / 1,200.3, `xyz-no-hit` 28.4 / 115.0, `zephyr 0482` 44.7 / 235.5, `café` 117.9 / 406.7, `بقالة` 82.5 / 269.8, `5.25` 80.1 / 177.0. Android `Market Maple` 40.2 / 47.0, `apples` 41.7 / 44.0, `xyz-no-hit` 39.3 / 42.2, `zephyr 0482` 40.7 / 48.1, `café` 42.7 / 51.4, `بقالة` 78.7 / 86.4, `5.25` 41.1 / 46.6.

**iOS.** At the coordinator's request the iOS search agent runs `RegisterTypingBenchTests` itself, alternating the base commit with its candidate on its own simulator. The Android search agent reruns the Android benchmark interleaved. The desktop comparison alternates the base register (`49e74997`) with this branch's once the desktop register change is ready.
