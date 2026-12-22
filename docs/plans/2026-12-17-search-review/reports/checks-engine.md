# Release checks, Rust column · report

> The `register_ids`, `release_compare` and `search_bench` examples this report ran were removed on 21 December 2026; they are in Git history before that date.

Search UrBudget (Request 57) · the R column of release checks S01–S15, with the December release · [Plan](../../2026-12-17-app-wide-search.md) section 7 · [Tracker](../tracker.md) · [Inventory](../../../archive/2026-12-17-search-review/inventory/engine-checks.md) · [Register contract](../register-contract.md)

Branch `worktree-agent-ae21ef3465cc6f552`, worktree `.claude/worktrees/agent-ae21ef3465cc6f552`. It started on the combined commit `1ec0d2cd` (December and Search) and has `lead/merge` at `7ce71bb3` (the desktop column) merged in, for the three findings the desktop column sent to the engine. Nothing pushed; `main`, `lead/merge` and `lead/search` untouched. The December build without Search, `ce4c9093`, was checked out read-only in a scratch worktree for S05 and S15 and removed afterwards.

## Commits

| Commit | What |
| --- | --- |
| `dc6be9c1` | The new tests: `search::checks` in `urbudget-core` (nine tests for S01, S02, S03, S10 and S13) and one services test for S12. Two examples: `register_ids` (the matcher's receipts per workload keystroke, for the بقالة count) and `release_compare` (S05 and S15 against December). The inventory. |
| `1dbafe41` | `release_compare` as measured in rounds 1–3: CPU time, retired instructions, footprint, and the register's held memory from a cold prepare. |
| `850f128e` | `lead/merge` at `7ce71bb3` merged in. |
| `850ccf0a` | **Three engine fixes from the desktop column** (S02 twice, S11), each with its tests; the regenerated `shared/fixtures/search-destinations.json`; contract sections 4 and 7 and register contract section 2. |
| this report's commit | This report; `release_compare` with each thread's own instructions (rounds 4–5). |

**My own checks found no engine defect.** The desktop column found three, all fixed here in `850ccf0a` ([S02](#s02-transfers), [S11](#s11-destinations)). Two other findings belong to the clients and the contract, and the fixes need client follow-ups (see [For the lead](#for-the-lead)).

## Where and how

- **Machine.** The host Mac (14 cores, macOS 27), cargo stable, `CARGO_INCREMENTAL=0`, `--locked --offline`. The target folder was seeded from `lead-merge` with `cp -c`.
- **Load.** The machine was shared with simulators, emulators and other agents' builds throughout. Load averages ran from 6 to over 1,000. Wall times are inflated by that and vary run to run, so S05 and S15 compare **retired instructions** first, then CPU time (this thread's, and the whole process's when nothing else runs in it), then wall time, and alternate base and candidate.
- **Data.** All synthetic:
  - `docs/plans/2026-12-17-search-review/search-sample.json` (the sample budget; `sample()` in the tests);
  - `shared/fixtures/search-register.json` (64 register cases);
  - `shared/fixtures/saved-views-v2.json` (views v1–v4 and schema 1);
  - `shared/fixtures/subcategories.json` (A4 at schema 3);
  - the search workload, `test_support::search_workload::build()`: 50,611 transactions, 420 subcategories, 52 keystrokes, today 17 December 2026, SAR. Written by `cargo run --locked --offline --release -p urbudget-core --features test-support --example search_workload -- <scratch>/workload.json`: 24,394,993 bytes, sha256 `6b267b9c244955bdd6faeacec707682b2ece506e34b8d389b8b280a7b7c0537e` (the same as [engine-2](engine-2.md)).

## The R column

| Check | Status | Evidence |
| --- | --- | --- |
| S01 Shared matcher | **Passed** | 64 shared register cases (the ten README examples, split isolation, zero hits, strict and inclusive 72.40); whole-receipt export and an empty scope exporting nothing; deletions in every read; See all equal to the register on all 260 workload states. |
| S02 Transfers | **Passed** after two fixes | One receipt in the Savings register (two receiving rows) and in global search; Reserve finds only the 30 leg; flags and clearing stay with their leg; ledger, reconciliation and bank-matching leg tests. **Fixed** (found by the desktop column): `account:Savings Reserve` and `account:Savings Vault` on All accounts found nothing, and "Did you mean" garbled `account:` queries. |
| S03 Saved views | **Passed** (engine) | v1–v3 read and write back unchanged; last month advances, custom days stay; strict `>54.20` and inclusive `<=72.40` kept; both account forms; schema 1 keeps inclusive bounds. v4 is refused, not read with fields dropped: a client defect follows from it (below). |
| S04 Attention | **Passed** (engine) | The seven measured cases count the same in every read; the guide's threshold of five; the shared fixture; a client summary never makes an all-clear; Search and See all count Needs a category through the day. |
| S05 Register performance | **Passed** (engine part) | Against December `ce4c9093`, same machine, release builds, the 50,611-transaction workload, alternating rounds: a save retires the same instructions (4,737 against 4,747 M at p50), alone, with the register and search open, and while another thread types into both (the saving thread's own count: 4,733 M at p50). `register_query` costs 51 / 65 M instructions per keystroke (p50 / p95), allocates at most 1.60 MB (a ledger copy is 135.2 MB), and its index holds 55.7 MB. Input-to-render p95 is each client's. The بقالة count: the candidate is right on all 14 differing keystrokes. |
| S06 Reach | No R part | Client checks only. |
| S07 Same answer | **Passed** | Both paths to December Groceries: 64.20 spent on `small:0`, `mixed:0` and `credit:0`, 135.80 available; at scale the S07 view agrees with the register (3 rows, 3 lines). |
| S08 Subcategories | **Passed** | A4 at schema 3: Food 55, Groceries 40, Coffee 5, plain 10, available 445 in the parent, card reserve 45; duplicate, archived and invalid references read as the breakdown reads them. |
| S09 Bills and loans | **Passed** | On 17 December the seven-day window includes the 24th and excludes the 25th; today is one day; paused templates, posting links, grouped missed dates, partial payments, no-plan terms, paired arrears, optional-only shortfalls, split card payments, unknown funding. |
| S10 Ambiguity and evidence | **Passed** | Plan offers billing, payoff plans and the export apart (no export on Android); a payee, category and lesson sharing a name stay three results; two cards, duplicated child paths and holdings ask which; linked and unlinked credits, changed defaults, missing evidence. |
| S11 Destinations | **Passed** (engine) after a fix | Every destination a page returns is registered and offered on its platform; the exported registry equals the shared fixture; arguments are checked; revalidation at selection (missing, stale, access, capability). **Fixed** (found by the desktop column): seven destinations were offered on the desktop with nothing to land on; four are now the phones' only, three need a category on the desktop. The desktop must drop four handlers to match (below). |
| S12 Navigation and freshness | **Passed** (engine) | New: a switched budget with the same ids and token is refused until refreshed, then answers with its own rows; the next day is bound to its own context and day. Stale and superseded requests are refused; patches refresh and a gap rebuilds once; language epochs. |
| S13 Language and access | **Passed** (normalization); **blocked** (13 catalogs) | بقالة with and without marks or tatweel, ألوان, `٧٢٫٤٠`, `７２．４０`, Turkish İ/ı, ß, full width, mixed scripts and VND reach the same receipts; the currency code is never a word. The 13 non-English phrase catalogs wait for translation: `every_locale_has_phrases_for_every_intent` fails, as expected. |
| S14 Privacy | **Passed** (engine) | Private rows need access and hidden amounts hide excerpts; holding identifiers are never searchable; only allowlisted fields are indexed; searching writes nothing (same token, no draft, no undo); update-required budgets show no private rows. |
| S15 Search performance | **Passed** (engine part) | Cold index 2.94 G instructions; warm keystroke 66 / 119 M instructions and 22 / 31 ms CPU (p50 / p95); refresh after an edit 1.59 G instructions; at most 13.1 MB allocated per keystroke, so no ledger clone. With both open the engine holds 132 MB more than December (about 56 MB of it the matcher index kept twice), and its peak during an edit is 223 MB higher. Cancellation is a behaviour test. Wall times at loads of 470–950 don't judge the plan's targets. |

## Evidence by check

### S01 Shared matcher

- `search::matcher::tests::the_shared_register_cases` runs all 64 cases of `shared/fixtures/search-register.json`. They include the README's ten examples, split isolation (`apples` hits `mixed:0` only), zero hits, and the bounds at 72.40: `>72.40` gives 3 receipts and `>=72.40` and `≥72.40` give 4, `<72.40` gives 4 and `<=72.40` gives 5, with the same for chips.
- `search::checks::s01_export_is_whole_receipts_and_an_empty_scope_exports_nothing` (new). Exporting the receipt `apples` found writes both of its lines, "Split (1/2) apples" and "Split (2/2) soap". `{"ids": []}`, with or without an account, writes the header only. Only an export with no scope at all writes the whole register.
- `search::checks::s01_a_deleted_receipt_is_gone_from_every_read` (new). "Maple" gives `other, small, mixed`; after `small` is deleted, a fresh index and a refreshed one both give `other, mixed`, and global search no longer shows `transaction:small`.
- Pagination: `search::tests::a_broad_query_pages_through_every_match`, and the cursor checks in the services test `a_query_is_bound_to_its_session_context_and_request_number`.
- Global search and See all, at scale: `search::tests::the_transactions_group_is_what_see_all_opens` and `transactions_are_the_matchers_receipts_and_lines`, then `examples/search_see_all.rs` on the workload. Its output line:

  `"seeAll":{"compared":260,"differ":0,"examples":[],"groupP50Ms":4.8,"groupP95Ms":8.9,"registerP50Ms":4.1,"registerP95Ms":8.0}` (index 94.4 ms, register prepare 106.6 ms, load 26–39).

### S02 Transfers

- `search::checks::s02_a_transfer_is_one_receipt_with_its_legs_apart` (new). On the Savings register, an empty query gives one receipt with two receiving rows and lines `legs:0, legs:1`. "Reserve" gives `legs:1` only, "Vault" `legs:0` only, "30" `legs:1` only; "50" (the side's total) gives the receipt. Blue (cleared) with Uncleared gives nothing, red with Uncleared gives `legs:1`. Global search with the Savings chip shows one `transaction:legs` row, and See all lists it with total 1.
- `search::matcher::tests::a_whole_transfer_reads_its_own_side` and `money_back_reads_on_a_legs_side`.
- **Fixed: an account named on All accounts now reads that account's legs.** Found by the desktop column. The sample's one receipt moves 50 from Checking to Savings in two legs: `legs:1`, 30, memo Reserve, red flag, uncleared; and `legs:0`, 20, memo Vault, blue flag, cleared. On All accounts, `account:Savings Reserve`, `account:Savings Vault` and the same words with the Savings chip found nothing. The matcher read a receipt on All accounts by its own side only (Checking's), and Reserve and Vault are memos on Savings' side.
  - **The fix** (`search::matcher`). When a query on All accounts names an account (a chip with or without an id, or `account:` typed) and the receipt's own side doesn't match, the matcher reads it on a side belonging to a named account. The matched lines are that side's. A word alone still reads only the receipt's own side, so plain "Reserve" on All accounts finds nothing, as contract section 7 change 2 says; `receivingRows` stays 0 on All accounts. Global search's row names the leg's memo as what matched (`run::matched_field`).
  - **Test:** `search::checks::s02_an_account_named_on_all_accounts_reads_the_legs_where_they_arrive`. Typed: `account:Savings Reserve` → `legs` with `legs:1`; Vault → `legs:0`; `acct:sav reserve` → `legs:1`. With the Savings chip: Reserve → `legs:1`, Vault → `legs:0`. `account:Savings is:red` → `legs:1`, and blue with uncleared → nothing. Unchanged: `account:Savings` alone → both lines; "Reserve" alone → nothing; `account:Checking Reserve` → nothing; the Savings register's "Reserve" → `legs:1` with one receiving row. Global search: `account:Savings Reserve`, Vault and the chip give `transaction:legs` with that one line, matched Memo, excerpt Reserve or Vault; "Reserve" alone shows no row.
  - All 64 shared register cases still pass unchanged, including "Account chip: the legs reach Savings". New cases were not added to `shared/fixtures/search-register.json`, because the desktop, iOS and Android stand-ins read it and I may not change them; the clients' follow-up is in [For the lead](#for-the-lead).
- **Fixed: "Did you mean" keeps typed fields.** Also found by the desktop column: `account:Savings Vault` was offered "Search for “accounts savings vault” instead" and "Search for “account Saving vault” instead". Suggestions rebuilt the whole text from folded units, so a field's prefix and the account's name were "corrected" too.
  - **The fix** (`search::query::typed_words`, `search::run::suggestions`). Each typed word now keeps its place in the text and whether it is free: not a field (`payee:`, `account:`, `is:` and the rest), not a comparison, not an amount, not in quotes. Only a free word is corrected, in place, and the rest of the text stays as typed. Filter chips come from free words only. With nothing else to correct, nothing is offered.
  - **Test:** `search::checks::s02_suggestions_keep_typed_fields_and_correct_only_free_words`. `account:Savings Vault`, `account:Savings Reserve`, `account:Savings Vualt` and `acct:Savings vault` get no correction that changes the field and no chip; `account:Savings Vault` gets none at all. `Mapel` → `Maple`; `account:Checking Mapel` → exactly `account:Checking Maple`; `payee:"Maple Market" Grocceries` → exactly `payee:"Maple Market" Groceries`; `groceries checking` still offers the Checking chip. The existing suggestion checks in `search::tests::s10_ranking_examples` (Mapel, the 03/04 date) and `s10_maple_last_month_offers_november` (the period) pass unchanged.
- The ledger side, all passed: `ledger::tests::split_transfer_conserves_cash_and_clears_independently`, `ledger::tests::expanded_legs_keep_parent_classification_and_independent_payees`, `domain::tests::transfers_are_conserved_and_clear_independently`, `reconciled::tests::a_split_transfer_leg_is_its_own_posting`, `reconciled::tests::a_transfer_asks_for_its_protected_reconciled_incoming_side_only`, the three `bank_import` leg tests, and `ynab::tests::split_transfer_leg…`. Running balances and the desktop's two incoming rows are client checks.

### S03 Saved views

- `search::checks::s03_saved_views_read_as_written_with_their_bounds` (new) reads the bytes in `shared/fixtures/saved-views-v2.json`:
  - v1, v2 and v3 parse as a `Query` and serialize back equal to the stored `query` (no rewrite on read);
  - v1's last month is November on 17 December and December on 5 January;
  - v2's custom days stay; its bounds read as `(Gt, 5420)` and `(Lte, 7240)`; the view's own account is Checking and its account chip Savings; nothing matches all of it, and asking doesn't fail;
  - v3 has all dates; its words fold to `قهوه`, `كبيره` (a phrase), `\`, `50/50`, `cafe`, `🍰`;
  - schema 1 keeps `>= 50.00` and `<= 90.00`, and "all" is unrestricted.
- **v4**, written by a later build with unknown `mode` and `weight` fields, is refused with "unknown field", and `register_query` answers `REGISTER_BAD_QUERY:`. The engine refuses rather than silently dropping the fields, which is the safe choice. What a client does with it is below.
- `search::query::tests::the_wire_form_round_trips_and_refuses_what_it_does_not_know` and `presets_work_out_against_the_day`.

### S04 Attention

All passed: `attention::tests::the_seven_measured_cases_count_the_same_everywhere`, `the_guide_waits_for_five_before_it_says_so`, `the_shared_fixture_is_the_engines_answer`, `client_groups_merge_typed_and_never_make_an_all_clear_from_partial_data`; `search::tests::s04_attention_and_needs_a_category_come_from_the_shared_reads` and `needs_a_category_counts_through_the_day_in_search_and_see_all`; `search::matcher::tests::needs_a_category_follows_the_ledger` and `a_count_opens_exactly_the_engines_set`; `widgets::tests::needs_a_category_payees_match_a_search_per_entry_on_the_shared_fixtures`; the services test `a_malformed_attention_summary_is_refused_and_never_read_as_all_clear`. Refreshing a local notice while opening it is a client check.

### S05 Register performance and the بقالة count

**What the engine's part is.** December's register filtered in each client (TypeScript, Swift `RegisterIndex.swift`, Kotlin). The December engine has no `search` module and no `register_*` method (`register_prepare` answers "Unknown native service command" at `ce4c9093`), so it spent nothing per keystroke. The engine's part of S05 is therefore what the shared matcher adds:

- what one keystroke costs in `register_query`, and that it copies no ledger;
- what the register's index holds;
- that saves are no slower with the register open, alone and while typing.

Input-to-render p95 per client is each client's column.

**How it was measured.** `examples/release_compare.rs` drives each build only through `NativeRuntime::dispatch`, so the same source compiles on both commits. December is `ce4c9093` in a read-only scratch worktree; the candidate is this branch. Both are `--release` with `CARGO_INCREMENTAL=0`, on the same 50,611-transaction workload (sha256 above), alternating base and candidate. It reports:

- wall time, this thread's CPU time, the process's CPU time, and the instructions retired (the process's, from `proc_pid_rusage`; from rounds 4 and 5 also the calling thread's own, from `thread_selfcounts`);
- a counting allocator's bytes held, peak and allocated per step;
- the physical footprint, and `/usr/bin/time -l`'s maximum resident set.

**Read the instructions, not the times.** Load averages were 470 to 950 in rounds 1–3 and 98 to 180 in rounds 4–5. Under that load a thread's wall time is mostly waiting, and its CPU time grows several-fold when it lands on an efficiency core. Retired instructions don't change with load or the kind of core: three rounds of the same step agree within 1–3 %. MB here are 2^20 bytes.

Rounds 1–3 (load 472–951). The candidate here is the engine at `1ec0d2cd` with this harness, before this branch's fixes. Medians of the three rounds, with each round's value:

| Step | December `ce4c9093` | Candidate |
| --- | ---: | ---: |
| Open the budget (`save_budget`), M instructions | 8,488.6 (8,488.6 · 8,532.9 · 8,467.4) | 8,479.5 (8,448.3 · 8,689.0 · 8,479.5) |
| Open the budget, thread CPU ms | 1,917.7 | 1,848.3 |
| Held with the budget open | 148.5 MB | 148.5 MB |
| A ledger copy (`saved_budget`'s reply) | 135.2 MB | 135.2 MB |
| 12 saves alone (`native_apply_patch`), M instructions p50 / p95 | 4,746.5 / 4,856.9 | 4,736.6 / 4,846.0 |
| 12 saves alone, thread CPU ms p50 / p95 | 1,068.9 / 1,250.1 | 1,045.9 / 1,151.3 |
| 12 saves alone, wall ms p50 / p95 | 3,901.8 / 12,198.4 | 2,951.2 / 6,687.8 |
| Peak held during saves alone | 495.6 MB | 495.6 MB |
| Register: prepare, cold, M instructions / thread CPU ms | no register read | 1,417.2 / 291.3 |
| Register: index held | none in the engine | 55.7 MB |
| Register typing, 52 keystrokes × 3, M instructions p50 / p95 | 0 (filtered in each client) | 50.9 / 64.6 |
| Register typing, thread CPU ms p50 / p95 | — | 16.7 / 24.4 |
| Register typing, wall ms p50 / p95 | — | 27.8 / 105.0 |
| Register typing, allocated per keystroke p50 / max | — | 1.53 MB / 1.60 MB |
| Register typing, peak above what was held | — | 0.4 MB |
| 12 saves with the register and search open, M instructions p50 / p95 | — | 4,724.5 / 4,785.3 |
| 12 saves with both open, thread CPU ms p50 / p95 | — | 1,051.0 / 1,157.8 |
| Register prepare again after each save, M instructions / thread CPU ms p50 | — | 1,385.6 / 259.8 |
| 12 saves while another thread types (`register_query` and `search_query`), thread CPU ms p50 / p95 | — | 1,334.8 / 1,488.5 |
| That typing during the saves, wall ms p50 / p95 (n 378–450) | — | 70.0 / 403.1 |

Rounds 4 and 5 (load 98–180) are on the final engine, `850ccf0a` with the three fixes. They add **the saving thread's own instructions** (`thread_selfcounts`), so a save can be compared while another thread types. Process instructions can't do that, because they include the typist. Medians of the two rounds:

| Step | December `ce4c9093` | Candidate `850ccf0a` |
| --- | ---: | ---: |
| 12 saves alone, the saving thread's M instructions p50 / p95 | 4,728.6 / 4,844.8 | 4,724.0 / 4,811.0 |
| 12 saves alone, thread CPU ms p50 / p95 | 954.0 / 1,105.8 | 967.5 / 1,021.1 |
| 12 saves with the register and search open, the saving thread's M instructions p50 / p95 | — | 4,723.1 / 4,813.1 |
| **12 saves while another thread types into both, the saving thread's M instructions p50 / p95** | — | **4,733.3 / 4,792.4** |
| The same saves, thread CPU ms p50 / p95 | — | 1,349.2 / 1,667.1 |
| The same saves, wall ms p50 / p95 (alone: 2,566.0 / 4,028.3) | — | 2,525.2 / 7,030.3 |
| That typing during the saves, wall ms p50 / p95 (n 378–396) | — | 75.5 / 315.5 |
| Register typing, M instructions p50 / p95 | 0 | 53.9 / 66.9 |
| Register typing, allocated per keystroke p50 / max; peak above | — | 1.53 MB / 1.60 MB; 0.4 MB |
| Register prepare, cold, M instructions; again after a save | — | 1,431.4; 1,385.3 |
| Peak held: saves alone; edits with both open; saves while typing | 495.6 MB | 495.6; 718.2; 721.5 MB |

A save while someone types retires the same instructions as a save alone (+0.2 % at p50, −0.4 % at p95), so it does no extra work. Its CPU time is 39 % higher, most likely because two busy threads share caches and memory bandwidth, and on this machine the efficiency cores too; I didn't measure which. Its median wall time is unchanged (2,525 against 2,566 ms). The workload's keystrokes name no account, so the S02 fix's extra reading never runs in them. Instruction counts differ by up to 5 % from one session to the next even for the same December binary (opening: 8,489 M in rounds 1–3, 8,899 M in rounds 4–5), so compare base and candidate within a session, not across.

**What this says for S05's engine part:**

- **Saves are no slower.** A save retires the same instructions on both builds (−0.2 % at p50, −0.2 % at p95 in rounds 1–3; −0.1 % and −0.7 % in rounds 4–5), alone, with the register and search open, and while another thread types into both. The engine does no index work inside a save; each client asks for the new index afterwards. While someone types, a save's CPU time rises but its work doesn't (rounds 4–5 above).
- **No ledger is copied per keystroke.** A register keystroke allocates at most 1.60 MB and holds 0.4 MB more at its peak; a ledger copy is 135.2 MB.
- **A keystroke costs 51 M instructions at p50 and 65 M at p95** in `register_query`. December spent nothing in the engine, since each client filtered its own rows; what that costs at input-to-render p95 is each client's column. For scale, the matcher's earlier measurement put the same query at 4.2–4.4 ms p50 on a quiet machine ([matcher](matcher.md)).
- **What the register holds:** a 55.7 MB index per prepared revision, built in 1.4 G instructions (291 ms of CPU here). After a save the client prepares again (1.39 G instructions) and releases the old one.

**The بقالة count: the candidate is right on all 14 keystrokes, and nothing was fixed.** The iOS comparison found December and the candidate counting different receipts on 14 of the workload's 52 keystrokes. To find out which was right, December's iOS filter was rebuilt in a Swift probe with Foundation's own folding, over the same workload. The probe uses `ce4c9093:ios/UrBudget/Core/RegisterIndex.swift`'s search text and `matching`:

- the text is payee, memo, date, the account and transfer account names, each line's category, child name, memo and payee, `Money.editable(size)` and `exactMoney(size, currency)` (`"1,234.56 SAR"`);
- it folds with `.caseInsensitive` and `.diacriticInsensitive`;
- every whitespace-separated term must be contained.

The probe was compared with `examples/register_ids.rs` (the matcher's All accounts receipts). It reproduced the iOS numbers exactly: 38 keystrokes are identical, and these 14 differ.

| Keystroke | December | Candidate | Only December | Only candidate | Why |
| --- | ---: | ---: | ---: | ---: | --- |
| `a` | 50,611 | 49,458 | 1,153 | 0 | December's text held the amount with its currency, "… SAR". These 1,153 receipts have no `a` anywhere but in " SAR". A currency code isn't a field the person wrote. |
| `ب`, `بق`, `بقا`, `بقال`, `بقالة` | 348; 185 ×4 | 3,021; 2,871 ×4 | 0 | 2,673; 2,686 ×4 | Payees and memos written with vowel marks (`بَقَّالَة`). Foundation's `.diacriticInsensitive` keeps Arabic harakat (checked: `"بَقَّالَة النُّور"` folded still doesn't contain `"بقالة"`); the README requires marks to fold. |
| `M`, `Ma`, `Mar` | 29,863; 9,787; 3,002 | 29,971; 9,978; 3,195 | 0 | 108; 191; 193 | Full-width payees, `Ｆｕｌｌ Ｗｉｄｔｈ Ｍａｒｔ`. Foundation keeps full width; NFKD folds it, and S13 requires full-width input to work. |
| `5`, `5.`, `5.2`, `5.25` | 28,937; 5,062; 504; 76 | 28,991; 5,164; 544; 80 | 0 | 54; 102; 40; 4 | Split line amounts. The matcher reads each line's amount (the plan's Split amount); December's text held only the receipt's. |
| `zephyr 04` | 213 | 237 | 0 | 24 | 18 receipts of exactly 4.00, because a word that reads as an amount also matches that amount ([register contract](../register-contract.md) section 3), and 6 with a line amount such as 8.04. |

What Foundation's folding keeps, from the probe `fold.swift` (`.caseInsensitive, .diacriticInsensitive`, locale nil), and the matcher folds:

| Input | Foundation | Kept |
| --- | --- | --- |
| `بَقَّالَة النُّور` | unchanged | fatha U+064E, shadda U+0651, damma U+064F; it does not contain `بقالة` (`false`) |
| `بـقـالـة` | unchanged | tatweel U+0640 |
| `ألوان` | unchanged | alef with hamza U+0623 |
| `Işık` | `isık` | dotless ı U+0131 |
| `Ｆｕｌｌ` | `ｆｕｌｌ` | full width U+FF46… |
| `٧٢٫٤٠`, `７２．４０` | unchanged | Arabic-Indic and full-width digits |
| `Café`, `İstanbul`, `Straße` | `cafe`, `istanbul`, `strasse` | (folded) |

Each difference is a rule the plan or the contract sets, so the candidate's counts are the right ones. `s13_a_word_never_matches_the_budgets_currency_code` and `s13_the_workloads_arabic_word_finds_marked_and_plain_spellings` keep the two largest causes tested.

Commands:

```
cargo run --release -p urbudget-core --example register_ids -- <scratch>/workload.json <scratch>/candidate.json
xcrun swiftc -O base.swift -o base && ./base <scratch>/workload.json <scratch>/candidate.json <scratch>/base.json
```

The Swift probes, `base.swift` and `fold.swift`, are in this report's [appendix](#appendix-decembers-ios-filter-as-a-probe) rather than in the repository.

### S07 Same answer

`search::tests::s07_both_paths_to_december_groceries_agree` (64.20 spent on `small:0`, `mixed:0`, `credit:0`; 135.80 available; a term and its lesson open separately). At scale, `search_see_all`'s `s07View`: `"agree":true,"count":3,"lines":3,"rowsFound":3,"spent":1100`, first answer 36.7 ms, warm p50 37.1 ms.

### S08 Subcategories

`search::tests::s08_subcategory_answers_match_the_resolver` (A4 at schema 3: Food 55.00, Groceries 40.00, Coffee 5.00, available 445.00 in the parent, card reserve 45.00), `s08_plain_spending_counts_only_lines_without_a_child` (plain 10.00), `s08_duplicate_archived_and_invalid_references_read_as_the_breakdown_does`, and `search::matcher::tests::subcategory_selectors_choose_lines`.

### S09 Bills and loans

`search::tests::s09_bills_and_loans`, `s09_a_window_never_widens` (on 17 December the seven days run to the 24th: water on the 24th is in, gym on the 25th is out; today is the 17th only), and `s09_partials_optional_shortfalls_card_splits_and_unknown_funding`.

### S10 Ambiguity and evidence

New: `search::checks::s10_a_bare_plan_offers_billing_payoff_and_export_apart` and `s10_a_name_shared_by_a_payee_a_category_and_a_lesson_stays_apart` ("Available" gives `category:avail`, `payee:Available` and `term:available` with three different destinations). Existing: `s10_ambiguous_names_ask_which_one`, `s10_ranking_examples`, `s10_maple_last_month_offers_november`, `s10_credits_defaults_and_missing_evidence`, `every_english_positive_example_is_recognized_and_every_ambiguous_one_gives_no_single_answer`, and `search::matcher::tests::money_back_marks_only_links_that_count`.

### S11 Destinations

- `search::tests::every_destination_a_page_returns_is_registered_and_offered`; `search::registry::tests::ids_are_unique_and_capabilities_known`, `the_coverage_table_is_registered`, `an_answer_with_no_contributions_opens_an_empty_view`, `arguments_are_checked`, `the_exported_registry_matches_the_shared_fixture`; the services test `a_destination_is_revalidated_at_selection`. Exact focus in each client, and previews that never save, are client checks.
- **Fixed: the desktop is offered only what it can land on.** The desktop column's `desktop/src/search/anchors.test.ts` found seven destinations the desktop was offered with no control to bring into view. I looked for a real desktop control for each in `desktop/src/search/routes.ts` and the pages it opens:

  | Destination | Desktop control | Decision |
  | --- | --- | --- |
  | `accounts.reconciledConfirm` (Confirm changes to reconciled entries) | None: the desktop has no such setting | Phones only |
  | `settings.flagNames` (Flag names) | None in Settings; flags are named only from a row's flag menu | Phones only |
  | `investments.pending` (Pending investment activity) | None: the desktop shows no pending activity | Phones only |
  | `learn.milestones` (First month) | None: the desktop's Learn has no First month section | Phones only |
  | `budget.moves` (Movement history) | Yes, on a category: the category's movement history (`moves`) | **Kept**, needs `categoryId` on the desktop |
  | `budget.snooze` (Snooze a target) | Yes, on a category: its target (`target`) | **Kept**, needs `categoryId` on the desktop |
  | `budget.forecastTreatment` (Forecast treatment) | Yes, on a category: its target (`target`) | **Kept**, needs `categoryId` on the desktop |

  - **The fix** (`search::registry`, `search::run`, the services' `resolve`). The first four are `PHONES` now, so the desktop is never offered them. For the other three, the registry's new `NEEDS_ON` says the desktop needs a `categoryId`. Search never offers them to the desktop by name alone, and `search_resolve` refuses one sent bare with `capability`. An answer that names the category still links them: How it adds up's "moves" opens the category's movement history. The phones open all three with or without a category, as before (Android and iOS have budget-wide pages for them).
  - **On the wire.** The export gains an optional `requiredOn`, `{"desktop": ["categoryId"]}`, on those three, and `shared/fixtures/search-destinations.json` is regenerated. No field changed meaning and none was removed, so `contract` stays 2; contract sections 4 and 7 say so. iOS decodes the fixture with its own `JSON` reader and Android with `JSONObject`, and both ignore a key they don't read.
  - **Tests:** `search::checks::s11_the_desktop_is_offered_only_what_it_can_land_on` (the four are iOS and Android only; the three keep the desktop and need `categoryId` there only; the export's `requiredOn`; asking for each by its English name offers none of the seven on the desktop and the six that can be typed on iOS (`investments.pending` is a record, reached only from a holding's row); How it adds up still links movement history on the desktop, with its category). Services: `search::tests::s11_a_destination_the_desktop_has_only_on_a_category_is_refused_bare` (bare on the desktop: invalid, `capability`; with a category: valid; bare on iOS: valid).
  - **The desktop tests, run from `desktop/`.** `npx vitest run src/search/anchors.test.ts` passes, because the desktop still has handlers for all seven and so the seven gaps it lists are the same. `npx vitest run src/search`: 42 passed, 2 failed.
    - `search.test.tsx` › routes › "has a handler or a stated exclusion for every desktop destination in the shared fixture" fails as it should: the desktop has handlers for `accounts.reconciledConfirm`, `settings.flagNames`, `investments.pending` and `learn.milestones`, which the registry no longer gives it. The desktop follow-up is in [For the lead](#for-the-lead).
    - `S12.test.tsx` › "S12: from a filtered report drill-down…" timed out at 5 s. It also times out, with two more of its tests, on the fixture as it was before this change, at load averages of 280–400, so it is the machine's load and not this change.

### S12 Navigation and freshness

- New: `search::tests::s12_a_switched_budget_with_the_same_ids_or_a_new_day_needs_a_refresh` in `urbudget-services`. Another budget with the same transaction ids and the same token is refused with `SEARCH_STALE_CONTEXT:` until the session is refreshed for it; then its pages carry its own context key and its own rows, and the first budget's context is the stale one. The next day needs no new index: the 18th's "What's due today?" answers for the 18th, bound to the 18th's context key.
- Existing: `a_query_is_bound_to_its_session_context_and_request_number` (older and repeated request numbers, another revision, a closed session, a cursor for another query), `a_newer_request_supersedes_a_running_one`, `a_patch_relative_to_the_index_updates_it_and_a_gap_rebuilds_once`, `a_language_change_starts_a_new_epoch_even_after_switching_back`, `new_sources_answer_with_the_sessions_context_key`; `search::index::tests::a_transaction_patch_reindexes_only_what_changed`; `search::matcher::tests::a_refreshed_index_answers_as_a_fresh_one`; `search::register::tests::prepare_query_and_release` and `the_oldest_index_goes_first`.
- Filters, month, scroll, drafts and Back are client checks.

### S13 Language and access

- New: `search::checks::s13_every_script_and_number_form_reaches_the_same_receipt`:
  - `بقالة`, `بَقَّالَة` and `بقاله` find both the marked memo and `بـقـالـة` (tatweel); `ألوان` and `الوان` find `ألوان للمفروشات` and not `ألف`;
  - `72.40`, `٧٢٫٤٠`, `７２．４０` and `72.4` find the same two receipts;
  - `istanbul`, `İSTANBUL`, `ISTANBUL`, `çarşı`, `carsi`; `isik`, `IŞIK`, `ışık`; `grossmarkt`, `strasse`, `STRAẞE`; `full mart`, `ＷＩＤＴＨ` each find their one receipt;
  - `cafe بقالة` and `café الحي` find the receipt with both words;
  - in a VND budget with `.` grouping, `25.000`, `25000`, `=25.000` and `>=25.000` find the 25,000 receipt and `>25.000` nothing.
- New: `s13_a_word_never_matches_the_budgets_currency_code` and `s13_the_workloads_arabic_word_finds_marked_and_plain_spellings` (on the small workload, the matcher's بقالة receipts equal an independent count over payee, memo and line payee and memo with marks and tatweel stripped, and outnumber the unmarked spelling alone).
- Existing: `search::normalize::tests::folding_covers_case_accents_and_scripts`, `discovery_folds_as_transactions_do_with_separators_as_spaces`, `amounts_read_in_the_budgets_format`; `search::matcher::tests::amounts_read_in_a_comma_budget`, `words_phrases_and_prefixes`; `search::tests::s13_scripts_match_their_plain_spellings`; `search::text::tests::*`; `search::intents::tests::a_pending_language_falls_back_to_english_phrases`; `search::learn::tests::a_language_is_built_without_changing_the_process_language`; the services language-epoch test.
- **Blocked on translation:** `search::intents::tests::every_locale_has_phrases_for_every_intent` fails because the 13 non-English catalogs have no phrases yet. Japanese composition, long translations, keyboard focus and screen readers are client checks.
- A note, not a defect: Russian `й` folds to `и` (the breve is a combining mark under NFKD), as Foundation folds it.

### S14 Privacy

`search::tests::s13_private_rows_need_access_and_hidden_amounts_hide_excerpts`, `s14_holding_identifiers_are_never_searchable`, `search::index::tests::only_allowlisted_fields_are_indexed`; services `runtime::tests::search_is_independent_and_withholds_what_it_may_not_show` (searching leaves the same token, no draft and nothing to undo; another budget's id and an update-required budget give no private rows; a practice budget reads as Open) and `app_and_learn_answer_before_the_budget_index_is_ready`.

### S15 Search performance

Same harness, same rounds and the same caveat about load as [S05](#s05-register-performance-and-the-بقالة-count). December had no search, so each search step is the candidate's alone, and memory is compared with December's budget open and saving.

Rounds 1–3, medians (each round in brackets where they differ):

| Step | Candidate |
| --- | ---: |
| Cold: `search_open` until the budget source is complete (index built), M instructions | 2,940.0 (2,942.0 · 2,768.7 · 2,940.0) |
| Cold: the same, process CPU ms / wall ms | 774.7 / 2,307.6 (1,087.5–3,215.0) |
| Warm: search typing, 52 keystrokes × 3 after a warm-up pass, M instructions p50 / p95 | 66.3 / 118.7 |
| Warm: thread CPU ms p50 / p95 | 21.8 / 31.3 |
| Warm: wall ms p50 / p95 | 59.3 / 268.9 (round 3: 26.8 / 56.6) |
| Warm: allocated per keystroke p50 / max | 3.27 MB / 13.10 MB |
| Warm: peak held above the start of typing | 9.2 MB |
| Refresh after an edit (`search_refresh` with the patch, until complete), M instructions / process CPU ms p50 | 1,592.4 / 463.1 |
| Refresh after an edit, wall ms p50 / p95 | 825.7 / 1,642.2 |
| A save with both open, M instructions p50 / p95 | 4,724.5 / 4,785.3 (alone: 4,736.6 / 4,846.0; December 4,746.5 / 4,856.9) |
| Saves while another thread types into both | see [S05](#s05-register-performance-and-the-بقالة-count) and rounds 4–5 |

Memory, December against the candidate:

| | December | Candidate | Difference |
| --- | ---: | ---: | ---: |
| Held with the budget open | 148.5 MB | 148.5 MB | 0 |
| Held with the budget, the register and search open | — | 280.5 MB | +132.0 MB: the register index 55.7 MB and the search session 76.2 MB |
| Peak held: December saving; the candidate saving with both open (prepare again, refresh) | 495.6 MB | 718.2 MB | +222.6 MB |
| Peak held during saves while typing | — | 718.7 MB | |
| Peak physical footprint, whole run (`/usr/bin/time -l`) | 544.9 MB (544.5 · 544.9 · 601.3) | 573.6 MB (559.2 · 671.7 · 573.6) | +5 % |
| Maximum resident set, whole run | 1,136.3 MB (1,136.3 · 1,136.1 · 1,176.0) | 1,480.8 MB (1,444.7 · 1,480.8 · 1,484.3) | +30 % |

"Peak held" is the counting allocator's bytes, a figure that doesn't depend on the machine; footprint and resident size depend on memory pressure and compression, which on this machine varied run to run.

Rounds 4 and 5 on the final engine (`850ccf0a`, load 98–180), medians: cold `search_open` until indexed 2,628.3 M instructions, 719.8 ms process CPU, 794.6 ms wall; warm search typing 69.8 / 121.7 M instructions, 20.4 / 31.2 ms thread CPU and 29.6 / 226.0 ms wall (p50 / p95), 3.27 MB / 13.10 MB allocated (p50 / max), 9.2 MB peak above; refresh after an edit 1,580.2 M instructions, 408.9 ms process CPU, 468.2 / 1,291.7 ms wall; held with both open 280.5 MB; peak held during edits 718.2 MB and during saves while typing 721.5 MB. The parsing that keeps typed fields for "Did you mean" (S02's second fix) runs once per keystroke over the typed text.

**What this says for S15's engine part:**

- **No per-keystroke ledger clone.** A search keystroke allocates 3.27 MB at p50 and 13.10 MB at most, against 135.2 MB for a ledger copy, and holds at most 9.2 MB more while typing.
- **Cold, warm and refresh are measured above.** The plan's targets are input to rendered result, so they belong to each client's column. The engine's own warm p95 is 31 ms of CPU and 119 M instructions, well inside 200 ms even here. Wall times at loads of 470–950 aren't a fair test of the targets: the earlier engine pass met them on a quiet machine (warm budget typing median p95 6.4 ms; first cold budget result 161–173 ms; [engine-2](engine-2.md)).
- **Cancellation** is covered as behaviour, by `a_newer_request_supersedes_a_running_one`, and not timed here.
- **Memory with both open is the cost to watch.** It is 132 MB more than December while both are open, and its peak during an edit is 223 MB more than December's peak for the same save. About 56 MB of the 132 is the same revision's matcher index kept twice: once by the register (`search::register`, 55.7 MB) and once inside the search session (`search::index::Index::register`). The tracker already lists "one shared register index per revision for Search and the register" as left to do. During an edit the peak also holds the register's old and new index together until the client releases the old one. Physical footprint rose 5 % and resident size 30 %.

## Commands and results

All from `crates/` with `CARGO_INCREMENTAL=0`, on `850ccf0a` (the fixes) unless it says otherwise.

| Command | Result |
| --- | --- |
| `cargo test --locked --offline -p urbudget-core --lib -- search::` | 70 passed, 1 failed (`search::intents::tests::every_locale_has_phrases_for_every_intent`, expected until translation); 19.9 s |
| `cargo test --locked --offline -p urbudget-core --lib -- search:: attention:: widgets::tests ledger::tests::split_transfer_conserves_cash_and_clears_independently ledger::tests::expanded_legs_keep_parent_classification_and_independent_payees domain::tests::transfers_are_conserved_and_clear_independently reconciled::tests::a_split_transfer_leg_is_its_own_posting reconciled::tests::a_transfer_asks_for_its_protected_reconciled_incoming_side_only bank_import ynab::tests::split_transfer_leg reports::tests::split_payees` | 191 passed, 1 failed (the same expected one); 10.6 s |
| `cargo test --locked --offline -p urbudget-services --lib -- search:: runtime::tests::search_is_independent runtime::tests::register_reads` | 12 passed; 3.5 s |
| `UPDATE_FIXTURES=1 cargo test --locked --offline -p urbudget-core --lib -- search::registry::tests::the_exported_registry_matches_the_shared_fixture`, then without `UPDATE_FIXTURES` | passed; the fixture gains `requiredOn` on three destinations and loses `desktop` on four |
| From `desktop/`: `npx vitest run src/search` | 42 passed, 2 failed, 64.4 s: the routes test (the four handlers, for the desktop to remove) and `S12.test.tsx`'s first test (a 5 s timeout under load, also on the old fixture) |
| From `desktop/`: `npx vitest run src/search/anchors.test.ts src/search/S12.test.tsx` | anchors passed (both tests); S12 timed out again at load 355–479 |
| Same, `S12.test.tsx` on the fixture before this change | 3 of 4 timed out at load 280–400 |
| `cargo run --locked --offline --release -p urbudget-services --example release_compare -- <scratch>/workload.json <label> <out>.json` under `/usr/bin/time -l`, built on this branch and in the `ce4c9093` worktree, rounds alternating base and candidate | rounds 1–3 and 4–5 above |
| `cargo run --locked --offline --release -p urbudget-core --example register_ids -- <scratch>/workload.json <scratch>/candidate.json` | the candidate's receipts per keystroke, for the بقالة count |
| `cargo run --locked --offline --release -p urbudget-core --example search_see_all -- <scratch>/workload.json` (on `dc6be9c1`) | 260 states compared, 0 differ |

At `dc6be9c1`, before the fixes, the same core and services commands gave 187 passed with the same expected failure, and 11 passed.

## For the lead

**The desktop column's three engine findings, fixed in `850ccf0a`:**

| Finding | Fix | Tests |
| --- | --- | --- |
| S02: on All accounts, `account:Savings Reserve` and `account:Savings Vault` (typed or with the chip) found nothing | A query naming an account reads a receipt on that account's side when its own side doesn't match; a word alone still doesn't (contract section 7 change 2) | `search::checks::s02_an_account_named_on_all_accounts_reads_the_legs_where_they_arrive` |
| S02: "Did you mean" offered “accounts savings vault” and “account Saving vault” | Only free words are corrected, in place; fields, quotes and amounts stay as typed; nothing offered when nothing else needs correcting | `search::checks::s02_suggestions_keep_typed_fields_and_correct_only_free_words` |
| S11: seven desktop destinations with no control | Four are the phones' only: `accounts.reconciledConfirm`, `settings.flagNames`, `investments.pending`, `learn.milestones`. Three are kept on the desktop with a category required there (`requiredOn`): `budget.moves`, `budget.snooze`, `budget.forecastTreatment` | `search::checks::s11_the_desktop_is_offered_only_what_it_can_land_on`; services `search::tests::s11_a_destination_the_desktop_has_only_on_a_category_is_refused_bare` |

**Client follow-ups these need (I may not edit the clients):**

1. **Desktop, S11.** Until this is done, `search.test.tsx` › routes › "has a handler or a stated exclusion…" fails, as it should.
   - `routes.ts`: remove the `HANDLERS` entries for `accounts.reconciledConfirm`, `settings.flagNames`, `investments.pending` and `learn.milestones`. Their four titles may then be unused.
   - `contract.ts`: `RegistrySpec` gains `requiredOn?: Partial<Record<Platform, string[]>>`.
   - `double.ts`: Go to skips a spec whose `requiredOn[context.platform]` isn't empty, as the engine now does.
   - `anchors.test.ts`: count `requiredOn.desktop` with `required`. Then the three kept destinations are only called with a category, where their handlers open the category's own control, and `KNOWN_GAPS` should become empty.
   - `search.test.tsx` › "opens every desktop destination with its required arguments": add `requiredOn.desktop` to the arguments.
2. **Desktop, S02.** The test stand-in `desktop/src/registerQuery.fixture.ts` should read a receipt on a named account's side as `search::matcher` now does, so that tests on the stand-in agree with the engine. The fixture cases it checks are unchanged and still pass in Rust.
3. **Android, S02.** `android/app/src/main/java/app/urbudget/nativeapp/RegisterIndex.kt` still has its own `matching` with a `search` filter. If any path still searches with it rather than the engine, it needs the same reading. I didn't trace this.
4. **Shared fixture cases.** Once the stand-ins follow, the four cases in the S02 test can join `shared/fixtures/search-register.json`: `account:Savings Reserve` → `legs:1`; the chip with Reserve; `account:Savings Vault` → `legs:0`; Reserve alone on All accounts → nothing.

**Client and contract defects found by my own checks (not fixed here; `desktop/`, `ios/` and `android/` untouched):**

1. **A saved view from a later build makes the register query fail.** `shared/fixtures/saved-views-v2.json`'s v4 (schema 2, with query fields `mode` and `weight` this build doesn't know) is refused by the engine. `Query` has `deny_unknown_fields`, so `register_query` answers `REGISTER_BAD_QUERY:`. Desktop's `savedViews.ts` `readable()` accepts terms with unknown extra keys, and `Register.tsx` `matcherQuery` sends `filters.terms` as stored. So opening such a view on desktop would probably end in a failed query rather than the "made by a newer version" repair the plan asks for. iOS and Android should be checked for the same path.
   - **Suggested fix:** a client lists a view whose query or terms have fields it doesn't know as newer (`broken`), and never sends it.
   - The register contract could say so in its saved-views section. The engine should keep refusing, since silently dropping `mode` would widen the view.
2. **December's iOS register matched the currency code.** "a", "s", "r" and "sar" found every receipt, because each row's text held "… SAR". This was fixed by the move to the shared matcher, and is listed so the iOS and Android before/after comparisons expect smaller counts for such keystrokes, not equal ones.

**Blocked:**

- **S13**: the 13 non-English phrase catalogs, on translation. Expected failures until then: `search::intents::tests::every_locale_has_phrases_for_every_intent` (seen) and `i18n::tests::every_message_in_the_code_is_translated…` (not run here; the lead's full suite).

**Not run here** (the lead's full suites):

- the full `urbudget-core` and `urbudget-services` suites;
- the existing `register_bench` and `search_bench` examples. `release_compare` covers the same steps against December, apart from cancellation, which `a_newer_request_supersedes_a_running_one` covers as behaviour.

**Housekeeping:**

- The scratch worktree at `ce4c9093` and its target were removed with `git worktree remove`.
- My first `git worktree add` met an existing `scratchpad/base` folder, and a pipe hid the failure, so the target was copied into it. I removed that copy (`base/crates`) and left the folder's earlier contents alone. I used `scratchpad/ae21/base` instead. Other sessions' scratch worktrees (`dchk-a16a/…`, `s57i/base`) were not touched.
- No translation catalogs were touched, and no English strings were added or changed. [The inventory](../../../archive/2026-12-17-search-review/inventory/engine-checks.md) notes that four destinations' English titles are no longer shown on the desktop.
- `desktop/node_modules` in this worktree is a symbolic link to `lead-merge`'s (the same `package-lock.json`, so nothing was installed); it is ignored by git and removed before this report's commit.

## Follow-ups after the app columns

Three engine findings from the iPhone and Android columns, fixed in the engine with each client following. One wire change, additive (contract section 7). No English strings were added or changed, and no catalogs were touched.

| Finding | Engine fix | Clients | Engine test |
| --- | --- | --- | --- |
| A group's `total` left out a best match lifted out of it, so "See all N" said one fewer than it opened; iPhone added it back itself (fix 4) | `run.rs`: the total counts the lifted match, and a scope's cursor counts it before its offset. Before, a scope's second page started one row early and repeated the last row of the first | iPhone shows `group.total` as it is (`SearchGroup.opens(best:)` and `SearchGroupKind.listing` removed). Desktop already showed `g.total` as it is ("Show all N"; its See all shows no count). Android shows no counts ("Show more", "See all matching transactions") | `a_best_match_lifted_out_of_its_group_is_in_the_groups_total`, `a_scopes_pages_after_a_lifted_best_match_list_every_receipt_once` |
| `transactions.needsCategory` had no `to`, so its list could hold later entries the count left out; iPhone dated it through the day itself (fix 5) | The registry takes an optional `to`. The attention answer's link carries the read's `as_of_date`; Go to's carries the context's day | iPhone uses the engine's `to` (its own fallback removed). Desktop opens a dated one as Budget's notice does (`needsCategoryOn`: the chip through the day, entered only), and its empty-field Go to row sends today. Android turns `to` into a `dateRange` chip from the start through the day, as its Budget notice does | `needs_a_category_opens_through_the_day_it_counts` (the link's `to`, Go to's `to`, and the matcher through that day lists only what was counted) |
| With no budget open, Go to offered what needs one ("add" on Welcome: Devices, New group, Add income, Add account) | `registry::WITHOUT_BUDGET` names what opens without a budget, by platform: library, Learn, the app's own settings, and the cloud account's pages on the desktop and Android. Under `Access::NoBudget` nothing else is offered. Exported as `withoutBudget` | Desktop already filtered its handlers by budget; `RegistrySpec` gains `withoutBudget`. Nothing to change in the phones' code. iPhone's `testS14HidingMidQueryPracticeAndEmptyLibrary` expected "add expense" to find something with no budget; its only match was Add transaction, so it now checks that Add transaction isn't offered and that "new budget" and "change language" are | `with_no_budget_go_to_offers_only_what_opens_without_one` (Go to on every platform, and on All "add expense" offers no Add transaction) |

Also corrected: `register-contract.md` section 2 said Android filters search's focused receipt itself. Since Android `13068650` it narrows through the shared matcher, as every other register does.

**Not changed (for the lead):**

- **Unapproved and Flagged** are also counted through the as-of day (`attention.rs`), and their links carry no `to` either. A receipt entered later, unapproved or flagged, is listed but not counted. The same fix would apply. I left it out of scope.
- **`UpdateRequired`** still offers every destination, as before. Only `NoBudget` is filtered.
- **Scopes with no budget.** The engine lists no scopes, so the empty Transactions and Budget scope chips on iPhone's Welcome are the client's chip row.
- **Desktop, unchanged:** the double (`double.ts`) still decides no-budget offers by area, and a transient register view (no ids) with the Needs-a-category chip can also show upcoming schedules. The engine's links now come dated, and those open entered receipts only.

**Commands** (from `crates/` with `CARGO_INCREMENTAL=0` unless it says otherwise):

| Command | Result |
| --- | --- |
| `UPDATE_FIXTURES=1 cargo test -p urbudget-core --lib search::registry::tests::the_exported_registry_matches_the_shared_fixture` | passed; the fixture gains `to` on `transactions.needsCategory` and `withoutBudget` on 18 destinations |
| `cargo test -p urbudget-core search` | 77 passed, 1 failed (`search::intents::tests::every_locale_has_phrases_for_every_intent`, expected until translation); the four new tests pass |
| `cargo test -p urbudget-services search` | 12 passed |
| From `desktop/`: `npx vitest run src/search --testTimeout=60000` | 47 passed (6 files), two new: routes › Needs a category through the counted day, dialog › the empty field's Needs a category through today |
| From `desktop/`: `npx tsc --noEmit -p tsconfig.json` | clean |
| From `android/`: `gradlew :app:testDebugUnitTest --tests '*Search*' --offline -PandroidAbis=arm64-v8a` | BUILD SUCCESSFUL; 45 tests, 0 failed, 1 skipped (`SearchRoutesTest` 12 with the new one, `SearchSessionTest` 13, `SearchControllerTest` 12, `RegisterIndexTest`, `RegisterPickTest` and others) |
| iOS | not run here; the iOS agent builds and runs `SearchReleaseChecksTests`, `SearchTests` and `SearchRoutesTests` |

`desktop/node_modules` was a symbolic link to `lead-merge`'s while testing, and `crates/target` a clone of its target; both were removed before the commit.

## Appendix: December's iOS filter as a probe

`base.swift`. It reads the workload and the candidate's output (for each line's resolved child name, which December's iOS took from the same resolver), and writes December's receipts per keystroke. Synthetic data only.

```swift
// December's iOS register search (ce4c9093 ios/UrBudget/Core/RegisterIndex.swift, `search("", amount)`
// and `matching`), rebuilt on the workload with Foundation's own folding, for counting.
import Foundation
let args = CommandLine.arguments
let doc = try! JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: args[1]))) as! [String: Any]
let cand = try! JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: args[2]))) as! [String: Any]
let children = cand["children"] as! [String: [String]]
let b = doc["budget"] as! [String: Any]
let keystrokes = doc["keystrokes"] as! [String]
func s(_ v: Any?) -> String { (v as? String) ?? "" }
func folded(_ t: String) -> String { t.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: nil) }
var accounts: [String: String] = [:]
for a in b["accounts"] as! [[String: Any]] { accounts[s(a["id"])] = s(a["name"]) }
var categories: [String: String] = [:]
for c in b["categories"] as! [[String: Any]] { categories[s(c["id"])] = s(c["name"]) }
// CurrencyText.format: no grouping for `editable`, "," and " SAR" after for `exactMoney` (Money.Format defaults; SAR pinned).
func number(_ amount: Int64, group: String) -> String {
  let whole = String(amount.magnitude / 100); let count = whole.count; var n = ""
  for (i, d) in whole.enumerated() { if i > 0 && (count - i) % 3 == 0 { n += group }; n.append(d) }
  let part = amount.magnitude % 100
  n += "." + (part < 10 ? "0" : "") + String(part)
  return (amount < 0 ? "-" : "") + n
}
var texts: [(String, String)] = []
for t in b["transactions"] as! [[String: Any]] {
  let id = s(t["id"])
  let splits = (t["splits"] as? [[String: Any]]) ?? []
  let names = children[id] ?? []
  let splitWords = splits.enumerated().map { i, p in
    "\(categories[s(p["categoryId"])] ?? "") \(i < names.count ? names[i] : "") \(s(p["memo"])) \(s(p["payee"]))"
  }.joined(separator: " ")
  let amount = (t["amount"] as! NSNumber).int64Value
  let size = Int64(amount.magnitude)
  let text = folded([s(t["payee"]), s(t["memo"]), s(t["date"]), accounts[s(t["accountId"])] ?? "", accounts[s(t["transferAccountId"])] ?? "",
                     splitWords, number(size, group: ""), number(size, group: ",") + "\u{00A0}SAR"].joined(separator: "\n"))
  texts.append((id, text))
}
var out: [String: [String]] = [:]
for k in keystrokes {
  let terms = k.split(whereSeparator: \.isWhitespace).map { folded(String($0)) }
  out[k] = texts.filter { _, text in terms.allSatisfy { text.contains($0) } }.map(\.0)
}
let textMap = Dictionary(uniqueKeysWithValues: texts)
try! JSONSerialization.data(withJSONObject: ["ids": out, "texts": textMap]).write(to: URL(fileURLWithPath: args[3]))
```

`fold.swift`, the folding probe (`xcrun swiftc -O fold.swift -o fold && ./fold`):

```swift
import Foundation
func f(_ s: String) -> String { s.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: nil) }
let cases = ["بَقَّالَة النُّور", "بقالة الحي", "بقالة", "بـقـالـة", "ألوان", "Café", "İstanbul", "Işık", "Straße", "Ｆｕｌｌ", "٧٢٫٤٠", "７２．４０", "SAR 5.25"]
for c in cases {
  let x = f(c)
  print(c, "->", x, Array(x.unicodeScalars).map { String($0.value, radix: 16) }.joined(separator: " "))
}
print("marked contains plain:", f("بَقَّالَة النُّور").contains(f("بقالة")))
```
