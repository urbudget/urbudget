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
| 01 storage, sync, F05 | 1 | wave-1 agent: format floor, storage protocol 4, adoption, update-required access, patches, edit review envelope, F05 core | in progress | — | |
| 02 accounts | 1 | wave-1 agent: whole brief on all platforms | in progress | — | |
| 03a subcategories and entry | 1 | two wave-1 agents: Rust core + client read models; B01/B04 provenance + editor split identity | in progress | — | |
| 03b rules, reimbursements, conversion | 2 | — | not started | — | |
| 04 imports | 2 | — | not started | — | |
| 05 occurrences and loan posting | 1 | wave-1 agent: calendar context, loan records, charges/classifier, occurrences, timeline, reads | in progress | — | |
| 06 payoff screens | 3 | — | not started | — | |
| 07 funding and Forecast | 1 | wave-1 agent: F11/B06 and F08 on all platforms | in progress | — | |
| 08 reports, views, read tools | 1 | wave-1 agent: spending visitor and F07 saved views | in progress | — | |
| 09 widgets and reminders | 1 | wave-1 agent: F18, snapshot contract (F19, B08), phones | in progress | — | |
| 10 privacy | 1 | wave-1 agent: steps 1–4 on all platforms | in progress | — | |
| UI references | 1 | wave-1 agent: baseline captures and reference map | in progress | — | |

## Integration log

| When | Merged | Result |
| --- | --- | --- |

## Decisions and discrepancies

| Date | Topic | Decision | Evidence |
| --- | --- | --- | --- |
| 2026-12-17 | Baseline | Start from `6d88dc5d`; the only change since `a58384e` is documentation. | `git diff --stat a58384e 6d88dc5d` |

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
| A1 | 03a | unexecuted | — | — | Not started |
| A2 | 03a | unexecuted | — | — | Not started |
| A3 | 03a | unexecuted | — | — | Not started |
| A4 | 08 | unexecuted | — | — | Not started |
| A5 | 03b | unexecuted | — | — | Not started |
| A6 | 03b | unexecuted | — | — | Not started |
| A7 | 08 | unexecuted | — | — | Not started |
| A8 | 03a | unexecuted | — | — | Not started |
| A9 | 08 | unexecuted | — | — | Not started |
| A10 | 03b | unexecuted | — | — | Not started |
| A11 | 01 | unexecuted | — | — | Not started |
| A12 | 01 | unexecuted | — | — | Not started |
| A13 | 03b | unexecuted | — | — | Not started |
| A14 | 03b | unexecuted | — | — | Not started |
| A15 | 01 | unexecuted | — | — | Not started |
| A16 | 03a | unexecuted | — | — | Not started |
| A17 | 04 | unexecuted | — | — | Not started |
| A18 | 04 | unexecuted | — | — | Not started |
| A19 | 01 | unexecuted | — | — | Not started |
| A20 | 03a | unexecuted | — | — | Not started |
| A21 | 08 | unexecuted | — | — | Not started |
| A22 | 09 | unexecuted | — | — | Not started |
| A23 | 03b | unexecuted | — | — | Not started |
| A24 | 08 | unexecuted | — | — | Not started |
| A25 | 08 | unexecuted | — | — | Not started |
| A26 | 03a | unexecuted | — | — | Not started |
| A27 | 03b | unexecuted | — | — | Not started |
| A28 | 03b | unexecuted | — | — | Not started |
| A29 | 01 | unexecuted | — | — | Not started |
| A30 | 03b | unexecuted | — | — | Not started |
| A31 | 04 | unexecuted | — | — | Not started |
| A32 | 08 | unexecuted | — | — | Not started |
| A33 | 08 | unexecuted | — | — | Not started |
| A34 | 08 | unexecuted | — | — | Not started |
| A35 | 01 | unexecuted | — | — | Not started |
| A36 | 03a | unexecuted | — | — | Not started |
| C01 | 02 | unexecuted | — | — | Not started |
| C02 | 02 | unexecuted | — | — | Not started |
| C03 | 02 | unexecuted | — | — | Not started |
| C04 | 02 | unexecuted | — | — | Not started |
| C05 | 02 | unexecuted | — | — | Not started |
| C06 | 02 | unexecuted | — | — | Not started |
| L01 | 06 | unexecuted | — | — | Not started |
| L02 | 05 | unexecuted | — | — | Not started |
| L03 | 05 | unexecuted | — | — | Not started |
| L04 | 05 | unexecuted | — | — | Not started |
| L05 | 07 | unexecuted | — | — | Not started |
| L06 | 07 | unexecuted | — | — | Not started |
| L07 | 05 | unexecuted | — | — | Not started |
| L08 | 01 | unexecuted | — | — | Not started |
| L09 | 01 | unexecuted | — | — | Not started |
| L10 | 05 | unexecuted | — | — | Not started |
| L11 | 07 | unexecuted | — | — | Not started |
| L12 | 06 | unexecuted | — | — | Not started |
| X01 | 01 | unexecuted | — | — | Not started |
| X02 | 01 | unexecuted | — | — | Not started |
| X03 | 01 | unexecuted | — | — | Not started |
| X04 | 03b | unexecuted | — | — | Not started |
| X05 | 04 | unexecuted | — | — | Not started |
| X06 | 07 | unexecuted | — | — | Not started |
| X07 | 10 | unexecuted | — | — | Not started |
| X08 | 05 | unexecuted | — | — | Not started |
| X09 | 09 | unexecuted | — | — | Not started |
| X10 | 01 | unexecuted | — | — | Not started |
| X11 | 08 | unexecuted | — | — | Not started |
| X12 | 08 | unexecuted | — | — | Not started |
| X13 | 05 | unexecuted | — | — | Not started |
| X14 | 05 | unexecuted | — | — | Not started |
| X15 | 07 | unexecuted | — | — | Not started |
| X16 | 04 | unexecuted | — | — | Not started |
| X17 | 09 | unexecuted | — | — | Not started |
| X18 | 01 | unexecuted | — | — | Not started |
| X19 | 01 | unexecuted | — | — | Not started |
| X20 | 02 | unexecuted | — | — | Not started |
| X21 | 05 | unexecuted | — | — | Not started |
| X22 | 05 | unexecuted | — | — | Not started |
| X23 | 01 | unexecuted | — | — | Not started |
| B01 | 03a | unexecuted | — | — | Not started |
| B02 | 07 | unexecuted | — | — | Not started |
| B03 | 04 | unexecuted | — | — | Not started |
| B04 | 03a | unexecuted | — | — | Not started |
| B05 | 02 | unexecuted | — | — | Not started |
| B06 | 07 | unexecuted | — | — | Not started |
| B07 | 09 | unexecuted | — | — | Not started |
| B08 | 09 | unexecuted | — | — | Not started |
| F05 | 01 | unexecuted | — | — | Not started |
| F07 | 08 | unexecuted | — | — | Not started |
| F08 | 07 | unexecuted | — | — | Not started |
| F11 | 07 | unexecuted | — | — | Not started |
| F16 | 10 | unexecuted | — | — | Not started |
| F18 | 09 | unexecuted | — | — | Not started |
| F19 | 09 | unexecuted | — | — | Not started |
