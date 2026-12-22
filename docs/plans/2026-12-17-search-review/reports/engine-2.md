# Search engine, second pass · report

> The `search_bench` example this report ran was removed on 21 December 2026; it is in Git history before that date.

Search UrBudget (Request 57) · global search on the matcher's modules; checks S07 (register view), S08, S09, S10 (open parts) and S15 · [Plan](../../2026-12-17-app-wide-search.md) · [Tracker](../tracker.md) · [Contract](../contract.md) sections 6 and 7 · [Inventory](../../../archive/2026-12-17-search-review/inventory/engine-2.md) · [First report](../../../archive/2026-12-17-search-review/reports/engine.md)

Branch `worktree-agent-a786f3c120cf11a0c`, worktree `.claude/worktrees/agent-a786f3c120cf11a0c`, based on `lead/search` at `50549013`. Nothing pushed; `main` and `lead/merge` untouched.

## Commits

| Commit | What |
| --- | --- |
| `36a028ca` | Global search on the matcher's `query`, `matcher` and `normalize`. `search::adapter` and `search::text::fold` are removed. |
| `45f2afbd` | S08–S10 engine tests. Children now resolve as Reports resolves them (the S08 fix). New example `examples/search_see_all.rs` (S07's register view and See all at scale). |
| this report's commit | This report, the inventory, `contract.md` sections 6 and 7, the tracker row. |

## What moved and what was removed

**Transactions and See all.** The text and chips become one `query::Query`, resolved on All accounts with `ResolvedQuery::resolve(…, account "", the context's day, the budget's number format)` and read by the session's `matcher::RegisterIndex`. That is the same call `register_query` makes.

- **The text** is what was typed. For a recognized question, it is the question's subject words.
- **The chips** map as desktop `registerHandoff.ts` maps them:
  - date chips intersect;
  - `account` becomes an account id;
  - `category` becomes a category id, with `plain` meaning No subcategory and `subcategoryId` meaning that child;
  - `payeeIs` is an exact payee;
  - `inflow`, `outflow`, `split` and `transfer` are kinds;
  - `unapproved` is approval needed, and `flagged` is any flag;
  - `needsCategory` is `categorization: needed` through the context's day. That is the shared set; `s04_…` still compares the two.
- **Paging.** Only the rows a page can show are built: the offset plus 201 (`select_nth_unstable`, then a sort). The group's `total` counts every match.
- **Rows.** Each row's `matched` field and memo excerpt come from the matched lines, using the matcher's rules. Its `lines` are the matcher's partial lines.
- **See all** sends the same text. With `needsCategory`, or with more than one date chip, it sends one `dateRange` ending on the context's day, because the register's own chip finds later entries too.
- **The session index.** `BudgetIndex` holds `register: RegisterIndex` in place of its own transaction text. A transaction patch refreshes it with the new `RegisterIndex::refreshed`, which reuses unchanged entries and rereads money-back marks. A change to names, the currency or schedules rebuilds it.

**Folding.** Names, intent phrases, Learn text and corrections fold with `normalize::discovery`: the matcher's `fold` after `digits`, with punctuation as spaces. It is in `normalize.rs`, with the old `text.rs` cases as its test. `text.rs` keeps only the word helpers: units, prefixes and typo distance.

**Removed:**
- `search/adapter.rs` (with its two tests, now run-level tests);
- `text::fold`, `push_folded`, `latin_base` and `tidy`;
- the index's `LineText`, `TxEntry`, `LineNames`, `decimal` and `Stats.text_bytes`;
- `Caches::needs_category`.

No other crate used any of them. The wire shapes are unchanged (`CONTRACT_VERSION` 2). Contract section 7 lists the value changes.

**Behaviour changes clients may see** (same JSON):

1. The Transactions group is the register's All-accounts result. A receiving leg's memo, a whole transfer's receiving memo and an imported payee no longer match in global search, as they don't in the All-accounts register. The Savings register still finds the leg (`index::tests::only_allowlisted_fields_are_indexed`). Making global search match any side would need a register-contract decision first.
2. Register syntax works in global search: `payee:`, quotes, `>20`, `<=72.40`, `is:split`.
3. A recognized question's See all searches its subject's words. It used to send the whole question, which the register couldn't match.
4. `subcategoryId` on rows, lines and answers is the resolved child (S08 below). Children that can't be picked aren't offered. Two same-named children of one parent both carry `ordinal`.
5. `ø`, `đ`, `ħ` and `ŧ` no longer fold to plain letters (the register never folded them). Half-width katakana now matches full-width.

## Evidence per check

Rust, host Mac (Apple M4 Pro, 48 GB, macOS 27), `CARGO_INCREMENTAL=0`, from `crates/`, at `45f2afbd`.

| Check | Input | Expected | Actual | Test | Status |
| --- | --- | --- | --- | --- | --- |
| S01/S07 one matcher: group = See all | `search-sample.json` (26 cases: words, Arabic digits, accents, `payee:`, quotes, `>20`, `<=72.40`, `is:split`, every chip kind, a category with `plain`, dates) and `search-engine.json` (4 cases) | Rows, lines and `total` equal what the See all destination opens in a register index of its own (desktop's handoff mapping) | Equal in all 30 | `search::tests::the_transactions_group_is_what_see_all_opens` | R pass |
| Adapter cases on the matcher | sample | 54.20 gives `mixed:0`, matched Amount. 72.40 + Groceries gives `mixed:0`. 18.20 + Groceries and soap + Groceries give nothing. بقالة finds `small` by Memo. "Elm counter" gives `mixed:1` by Payee. "market maple" gives 3. "maple vault" and "reserve" give nothing. A typed `>72.40` is a bound. | As expected | `…transactions_are_the_matchers_receipts_and_lines` | R pass |
| Needs a category through the day | sample with entries on the 17th and the 18th uncategorized, today the 17th | Group = `attention::needs_category` (only `small`); See all carries `dateRange 2026-11-28…2026-12-17` and opens the same lines | As expected | `…needs_a_category_counts_through_the_day_in_search_and_see_all` | R pass (new) |
| Paging a broad query | sample + 450 copies, "maple" | `total` 453 on every page, `more` with each cursor, every receipt once, date desc then id; All shows 3 rows with total 453 | As expected | `…a_broad_query_pages_through_every_match` | R pass |
| Index refresh | the register fixture with a payback deleted, a memo edited and a receipt inserted | Refreshed index answers every shared register case as a fresh one; reimbursed marks reread | As expected | `search::matcher::tests::a_refreshed_index_answers_as_a_fresh_one`, `search::index::tests::a_transaction_patch_reindexes_only_what_changed` | R pass |
| Zero matches never widen; fixtures | `search-sample.json`, `shared/fixtures/search-register.json`, decisions table | Unchanged results | The engine's and the matcher's tests pass; the services refresh test still finds the edit | `search::` in both crates | R pass |
| **S07 register view** | sample: "How much did I spend on groceries in December 2026?" | 64.20 on `small:0`, `mixed:0`, `credit:0`; the register view is `transactionIds [small, mixed, credit]` with no filters | As expected | `s07_both_paths_to_december_groceries_agree` | R pass |
| **S07 register view at scale** | 50,611-transaction workload: "How much did I spend on Groceries 0 this month?" | The answer's count equals its view's exact ids, every id found, no filters | 11.00 over 3; view 3 ids, 3 rows found, 0 filters, in every round | `examples/search_see_all` | Pass |
| **See all at scale** | workload, 52 keystroke states × (no chip, a category, this month, Needs a category, Outflow) = 260 | Group `total` = `register_query` count for its See all | **Base `50549013`: 75 of 260 differ** (e.g. "M" 19,862 vs 29,971; "a" 21,983 vs 49,458; "x" 0 vs 5,794; "apples" 12,248 vs 12,061). **Candidate: 0 of 260**, every round | `examples/search_see_all` | Pass (failed at base) |
| **S08 duplicate, archived and invalid references** | `shared/fixtures/subcategories.json` `lines` budget at schema 3 (valid, archived, plain, null, unknown, duplicate-ID, other-parent, tracking, investment, same-side, placeholder, a split with a null category; two same-named Dining Out children; a deleted category's child) | Spending answers for Food & Drinks and Dining Out, their lines and each child's figure equal `spending::breakdown`. Coffee is `r-valid` + `r-boundary`; Old label (archived) counts; unknown, duplicate-ID and null references are Food's own; Coffee on a Dining Out line is Dining Out's own. Duplicate-ID and deleted-parent children aren't offered, and a stale link to `sc-dup` counts 0. Old label is found inactive with its path. "snacks" gives two choices with ordinals 1 and 2. Transaction rows name the resolved child. | **At base every part failed**: lines carried the raw `sc-dup`/`sc-missing`; the plain row was 3.00 instead of 5.00; `sc-dup` and `sc-orphan` were offered; the stale `sc-dup` link counted 1.00; the first Snacks had no ordinal; rows carried `sc-dup`/`sc-missing`. **Now as expected.** | `s08_duplicate_archived_and_invalid_references_read_as_the_breakdown_does` | R pass (fixed) |
| **S09 unmarked partial payment** | engine fixture, mortgage plan from 28 Nov (missed), 600.00 to the mortgage on 10 Dec linked to nothing | Oldest first: November 900.00 behind, December 1,500.00 required; "What do I owe this month?" shows the same | `totalArrears` 90,000, `totalRequired` 150,000; timeline the same | `s09_partials_optional_shortfalls_card_splits_and_unknown_funding` | R pass |
| **S09 optional-only shortfall** | 1,700.00 plan (200.00 optional) due on the 20th | 1,500.00 held: not short. 1,400.00 held: short by 300.00. Search's list = the widget's | As expected | same | R pass |
| **S09 split card payment** | Checking 50.00 split: food 20.00 and 30.00 to Visa | Card payment: owed 0 (Visa balance 0), short 0, available = `visaPay` from `calculate_in`. Groceries spending counts only `t-split:0`. "visa" finds `t-split` on line `t-split:1` | As expected | same | R pass |
| **S09 unknown funding** | that split as a bill due on the 19th, Electricity funded | Widget: nothing short, incomplete. Search: `shortBillsUnknown`, `partial`, count 0, never `noShortBills`. Bills due lists it at 50.00 | As expected | same | R pass |
| **S10 linked and unlinked credits** | a refund, a reimbursement linked to `t-maple`, one linked to a deleted expense | All three credits listed; only `t-maple` gets a `reimburses` link; no pairing invented | As expected | `s10_credits_defaults_and_missing_evidence` | R pass |
| **S10 changed payee default; missing evidence** | Maple Market's saved default now Household, its receipt in Groceries; Shell with history only; the uncategorized kiosk | Maple: today Household (`savedDefault`), saved Groceries ×1. Shell: today Fuel (`history`). Kiosk: `none`, no saved category | As expected | same | R pass |
| S10 duplicated child paths | two "Snacks" under Dining Out | Choices told apart by ordinal | Fixed with S08 (above) | S08 test | R pass |

S09 and S10 needed no engine change.

## S07 register view and S15 · performance

**Workload:** the matcher's `search_workload`: 50,611 transactions, 52 keystrokes, today 17 December 2026, sha256 `6b267b9c…0537e`. It is the same file as the first report's.

**Benches:**

- **S15:** `crates/urbudget-services/examples/search_bench.rs`, unchanged. It calls `Runtime::dispatch` as the phones do, with reply JSON, under `/usr/bin/time -l`. The base binary was built from `50549013` in this worktree before any edit; the candidate is `45f2afbd`.
- **S07 and See all:** the new `crates/urbudget-core/examples/search_see_all.rs`, with a warm-up pass and three timed passes. For the base it was built from `git archive 50549013` in its own target directory.

**Rounds:** three, with base and candidate alternating (S15, then See all, each side in turn).

**Load:** the machine was quiet. The 1-minute load average was **3.6–9.5** before and after every step: round 1 9.5 → 5.9, round 2 5.9 → 4.7, round 3 4.7 → 3.6.

Medians are over the three rounds' p50 and p95. Wall time is given, with CPU in brackets.

| Measure | Plan target | Base `50549013` | Candidate `45f2afbd` | Candidate per round p95 | Status |
| --- | --- | --- | --- | --- | --- |
| App and Learn typing, n = 237 | p95 < 100 ms | 0.1 · 0.2 ms | 0.1 · 0.2 ms | 0.2, 0.2, 0.2 | **Met** |
| Warm budget typing, n = 156 | p95 < 200 ms | 18.5 · 51.4 ms (18.5 · 51.4) | **4.8 · 6.4 ms** (4.8 · 6.3) | 6.4, 6.2, 6.9 | **Met** |
| First cold budget result (12 opens) | < 1 s | median 141.5 ms (136.0–147.1) | median 164.8 ms (161.1–173.3) | — | **Met** (+23 ms) |
| Index ready after open | — | median 49.5 ms (47.3–53.9) | median 86.9 ms (85.0–94.9) | — | The matcher's prepare |
| Warm answers, n = 21 | the warm budget | 27.5 · 94.9 ms | 4.7 · 95.6 ms | 96.0, 92.9, 95.6 | Met. p95 is "What do I owe this month?" (loan timelines, about 95 ms), unchanged |
| Groceries questions (spend, available) | — | 40.3–43.5 ms per ask | 4.6–5.6 ms | — | Their Transactions group is now the matcher's |
| Cancellation: newer query | — | p50 17.9–18.6 ms; 60 of 60 older ones superseded | p50 4.3–4.6 ms; 60 of 60 | — | — |
| Refresh after an edit | — | patch 26.4–26.9 ms; new copy diff 51.4–52.0 ms | patch 40.9–42.6 ms; diff 62.2–66.5 ms | — | Edit found every time |
| Queries while saves commit | — | p95 135.2–140.0 ms (36 queries) | p95 15.9–17.3 ms (180–192 queries) | — | — |
| Memory: live heap with a session | — | 180.4 MB (session 32 MB); cold-open peak 222.5 MB | 224.5 MB (session 76 MB); peak 266.7 MB | — | +44 MB, see What's left |
| Process max RSS | — | 2.08 GB | 1.63–1.75 GB | — | Saves dominate |
| Largest reply | — | 9,469 bytes | 9,469 bytes | — | — |

**S07's register view on the workload** (`search_see_all`):

- "How much did I spend on Groceries 0 this month?" answers 11.00 over 3 transactions. Its view has the 3 exact ids, no filters, and every id is found, in every round on both builds.
- The answer took 45.6–48.1 ms first and 43.4–44.9 ms warm (p50) at base, and 32.4–34.1 ms first and 32.4–33.1 ms warm on the candidate.
- Reading the view's ids back takes under 0.01 ms.

**See all on the workload:**

| | Base | Candidate |
| --- | --- | --- |
| Group total ≠ See all count | 75 of 260 | 0 of 260 |
| Transactions group, own scope, 200 rows: p50 · p95 | 2.3–2.5 · 31.5–32.2 ms | 4.2–4.3 · 6.1–6.3 ms |
| `register_query` for its See all: p50 · p95 | 3.5–3.6 · 4.3–4.4 ms | 3.6–3.8 · 4.6–4.7 ms |

`register_query` itself is unchanged. The base group was quicker at the median because its stand-in matched less: "x" found nothing at base and 5,794 in the register.

The bench JSON files were in the session's scratch folder and were deleted at cleanup. The figures above are copied from them.

## Test counts

Per the lead's instruction, only the Rust core and services suites were run here; Tauri and desktop were not, because no wire shape changed. At `45f2afbd`, load 3:

| Suite | Command | Result |
| --- | --- | --- |
| Rust core and services | `cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` (from `crates/`) | **1,524 passed, 2 failed, 3 ignored.** Both failures are expected until Gemini's pass: `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used` and `search::intents::tests::every_locale_has_phrases_for_every_intent`. Core lib 1,088 passed; services lib 349. The lead's count at `3526a689` was 1,517 |
| Search's share | `search::` in core | 58 pass, plus `every_locale_has_phrases_for_every_intent`, which fails by design. Services' search tests pass |

This pass adds and removes no `t!` message, so it doesn't change what the i18n test reports.

## Files changed that other agents own

| File | Owner | What changed |
| --- | --- | --- |
| `crates/urbudget-core/src/search/matcher.rs` | matcher | `RegisterIndex::refreshed(budget, changed ids)` reuses unchanged entries for the session's patch refresh. `Clone` on the private `Name`, `Entry`, `Side` and `Line`. Test `a_refreshed_index_answers_as_a_fresh_one`. Matching is unchanged. |
| `crates/urbudget-core/src/search/normalize.rs` | matcher | `pub fn discovery`: `fold(digits(text))` with punctuation as spaces, for names and phrases. Test `discovery_folds_as_transactions_do_with_separators_as_spaces`. |
| `docs/plans/2026-12-17-search-review/contract.md` | engine (shared) | Section 6 rewritten (the modules called directly; what See all sends); one section 7 line. |

## For the client agents

- **iOS and Android S05.** Their register typing benches still time `RegisterIndex.matching`, which is now only the fallback (`reports/ios.md`, What's left). They should time the `register_prepare` and `register_query` path. On the host that query is 3.6–3.8 ms p50 and 4.6–4.7 ms p95 on the workload (above), and the core's `examples/register_bench` measures it alone. Nothing in this pass changes `register_query`.
- **No wire change, so no client change is required.** If a client builds its own temporary register from See all, it should read the destination's chips as sent. With Needs a category they now include one `dateRange` ending on the context's day. A client that shows chips in that view will show the date chip.
- **Search's rows now follow the All-accounts register** (behaviour change 1). A client test that expected a receiving leg's memo in global search should search that account's register instead.

## What's left

- **Memory.** A session's index is now the matcher's: 76 MB on the workload, where the stand-in's was 32 MB. A phone that opens Search and the register on the same revision holds two `RegisterIndex`es. The services could share one `Arc<RegisterIndex>` per revision token between `Sessions` and `RegisterReads`. Not done here.
- **Matching any side in global search** (a receiving leg's memo) would need a register-contract decision. Today All accounts reads each receipt from its own side.
- **13 phrase catalogs** (Gemini), and S13 in 14 languages, as before.
- **Tauri and desktop suites** are for the lead's final run.
