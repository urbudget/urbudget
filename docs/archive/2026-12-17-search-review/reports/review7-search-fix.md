# Review 7 finding A7-F3: widget snapshot fix · report

Search UrBudget (Request 57) · review 7, finding A7-F3 (major for `lead/search`) · [Tracker](../../../plans/2026-12-17-search-review/tracker.md)

Branch `worktree-agent-a8c63ff19f995829c`, based on `lead/search` at `ab448525`.

## Commits

| Commit | What |
| --- | --- |
| `5cfb28dc` | The widget snapshot looks up the Needs-a-category payees once per snapshot, plus the test that compares it with the old per-entry search on the shared fixtures. |
| this report | Measurements and test runs. |

## The finding

On `lead/search`, `widgets::snapshot_with` found each Needs-a-category entry's payee with
`b.transactions.iter().find(|t| t.id == n.transaction_id)`, a scan of every transaction for each
entry. So the snapshot cost grew with transactions × entries. The review measured 2.4–3.7× more CPU
for each doubling of the budget. The snapshot runs after every change on both phones.

## Fix

`crates/urbudget-core/src/widgets.rs`, new `needs_payees`:

- It builds a map from the set's transaction ids to their payees in one pass over the transactions.
  The pass stops once every id is found. Every entry then reads the map.
- It keeps the old answer exactly. The order is the set's (newest first), and an id saved twice gives
  its first transaction's payee, as `find` did. (The snapshot refuses a budget with a duplicate id
  anyway, so this case is reached only by calling `needs_payees` directly.)

`attention::needs_category` and its reply are unchanged, so no client sees a new field.

### The snapshot stays the same

- **In the tree:**
  `widgets::tests::needs_a_category_payees_match_a_search_per_entry_on_the_shared_fixtures`. It
  reads every budget in `shared/fixtures` and the search sample (`search-sample.json`), on
  2026-12-17 and on each budget's last transaction date. All 11 cases of
  `shared/fixtures/needs-category.json` are among them. It also reads a 614-transaction budget out
  of date order. It compares three things with the old per-entry search, kept in the test:
  - the full payee list;
  - the snapshot's `needsCategory` count;
  - the `needsCategory` nudge.

  It also checks the duplicate-id rule. A mutation check (an id's last transaction instead of its
  first) makes it fail.
- **Old and new builds, byte for byte:** a scratch program (not committed) built from `ab448525`
  and from `5cfb28dc`. It wrote the SHA-256 of the serialized snapshot for the same budgets and
  days as the test: 112 snapshots. 108 are identical, and the other 4 are refused by both builds
  with the same error. The six synthetic budgets below also gave identical SHA-256s in all 8 rounds.

## The same pattern elsewhere on search's paths

I looked at search's new code on the attention, `needsCategory` and widget paths for a scan of
every transaction inside a loop over entries. These were read:

- `attention.rs`: `needs_category`, `attention`, `funding_members` and `flagged`;
- `widgets.rs`'s diff from `lead/merge`, including `short_bills`;
- the `needsCategory` callers: `guide.rs`, `guide/journey.rs`, `assistant/mod.rs`, the search
  chip (`search/adapter.rs`, `search/run.rs`, `answers::Caches`) and the matcher;
- `commands.rs` and `runtime.rs`;
- the phones' readers of the reply (`Uncategorized.Counts` on both).

There was no other instance. The search chip already looks entries up through a `HashMap`
(`adapter::needs_lines`). So no further fix was needed. Three things are close to the pattern, and
none of them grows faster than the budget:

- **`attention::needs_category`, through `ledger::needs_category` and `spent_by`:** it scans the
  budget's accounts, and for a categorized line its categories, once for each line. That is linear
  in transactions, times the number of accounts plus categories. It measured 2.5 → 8.8 → 15.2 ms
  below.
- **`attention`:** it reads each planned loan's timeline twice (`attention.rs`, the forecast
  reasons and the loan repairs). Each read is a pass over the budget, but once per loan, not per
  entry. This is the review's "attention read" lead, a constant factor. It is left alone here.
- **`NeedsCategory::contains`:** a linear scan of the set's entries, and nothing calls it. It would
  become this pattern only if a loop over transactions called it.

## Measurements

**Method:** the review's, as it describes under "Performance: base against candidate".

- Old: `ab448525` (`lead/search`). New: `5cfb28dc`. Each was exported with `git archive` and
  had its own release `CARGO_TARGET_DIR`. The old tree's target was an APFS clone of the new one,
  so `urbudget-core` was cleaned there and rebuilt. The two binaries were checked to differ (old
  `e1c66e05…`, new `27145049…`, and only the new one has `needs_payees`).
- The same scratch example was in both trees:
  - `fixture()` from `desktop/src-tauri/tests/performance.rs`, unchanged;
  - `test_support::search_workload::build()`.
- Each round was one process: a warm-up, then 5 runs of each operation, today 2026-12-17. Old and
  new rounds alternated, 4 rounds per side.
- Process CPU came from `clock_gettime(CLOCK_PROCESS_CPUTIME_ID)` and wall time from `Instant`. The
  1-minute load was read at the start and end of each round.
- The tables give the median of the 4 rounds' medians.
- Synthetic data only.

**Budgets:**

| Name | Transactions | Needs-a-category entries | Shape |
|---|---|---|---|
| rep | 10,000 | 625 | 60 months, 60 categories (the review's) |
| long | 30,000 | 1,875 | 120 months, 100 categories (the review's) |
| l11 | 50,000 | 3,125 | 60 months, 100 categories, 24 schedules (the review's) |
| s10 | 10,000 | 625 | l11's shape |
| s30 | 30,000 | 1,875 | l11's shape |
| workload | 50,611 | 3,125 | the shared search workload: l11 with 500 receipts, five planned loans and labels |

s10, s30 and l11 differ only in their number of transactions, so they show the growth cleanly.

**Widget snapshot, CPU in ms:**

| Budget | Old | New | New ÷ old | Old rounds | New rounds |
|---|---|---|---|---|---|
| rep (10,000) | 26.2 | 21.9 | 0.83 | 25.6, 26.9, 28.4, 24.3 | 22.3, 21.5, 26.1, 17.7 |
| long (30,000) | 121.0 | 84.2 | 0.70 | 124.8, 117.2, 128.1, 112.1 | 83.8, 84.6, 91.4, 77.7 |
| l11 (50,000) | 253.8 | 132.8 | **0.52** | 259.3, 248.2, 264.2, 237.6 | 135.6, 129.9, 144.9, 129.1 |
| s10 (10,000) | 35.1 | 31.0 | 0.88 | 34.6, 35.6, 32.2, 35.8 | 30.3, 31.7, 40.0, 24.0 |
| s30 (30,000) | 127.4 | 82.8 | 0.65 | 128.2, 130.9, 126.6, 114.7 | 84.1, 81.5, 94.8, 71.3 |
| workload (50,611) | 437.5 | 320.6 | 0.73 | 449.4, 425.6, 413.3, 475.7 | 322.3, 318.8, 362.5, 278.0 |

Wall-time medians were within 3.3 ms of the CPU medians.

**Growth, same shape (s10 → s30 → l11):**

| | 10,000 | 30,000 | 50,000 | ×, 10k → 30k | ×, 30k → 50k | As a growth per doubling | CPU per transaction |
|---|---|---|---|---|---|---|---|
| Old | 35.1 | 127.4 | 253.8 | 3.63 | 1.99 | 2.26×, 2.55× | 3.5 → 4.2 → 5.1 µs |
| New | 31.0 | 82.8 | 132.8 | 2.67 | 1.60 | 1.86×, 1.90× | 3.1 → 2.8 → 2.7 µs |

- **Old:** the snapshot grows faster than the budget, and its cost per transaction rises with size.
  The old cost minus the new one is 4 → 45 → 121 ms. That grows ×10.9 for 3× the transactions and
  ×2.7 for 1.67×, close to the square of each (9 and 2.8). This is the per-entry search.
- **New:** the snapshot grows linearly, slightly less than the budget, with a flat cost per
  transaction.
- **The review's shapes (rep → long → l11):** old 26.2 → 121.0 → 253.8, new 21.9 → 84.2 →
  132.8. The long budget also has twice the months.

**On `lead/merge`, for comparison:** the review measured `lead/merge`'s snapshot at 427 ms on a
similar 50,611-transaction budget. That was in another session, and `lead/merge` was not measured
side by side here. On this Mac, the workload's snapshot now takes 320.6 ms, against 437.5 ms before
the fix. Most of what remains is A7-F1, the month worked out twice, which `lead/search` shares with
`lead/merge`. It is not part of this fix.

**The unchanged reads on the same budgets (CPU medians, old / new build):**

| Budget | `needs_category` | `attention` |
|---|---|---|
| s10 | 2.2 / 2.5 | 29.1 / 30.1 |
| s30 | 8.8 / 8.8 | 83.5 / 89.2 |
| l11 | 15.0 / 15.2 | 137.6 / 138.8 |
| workload | 17.1 / 17.2 | 563.2 / 558.1 |

Both grow linearly. On the workload, the attention read takes about 560 ms, in line with the
review's lead (596–691 ms). That cost comes from loans and history walks, not from this pattern.

**1-minute loads per round (start → end):**

| Round | Old | New |
|---|---|---|
| 1 | 13.4 → 13.1 | 13.1 → 9.7 |
| 2 | 9.7 → 7.3 | 7.3 → 8.0 |
| 3 | 8.0 → 9.1 | 9.1 → 30.8 |
| 4 | 30.8 → 181.9 | 181.9 → 122.2 |

Other agents' builds raised the load during round 4. With rounds 1–3 alone, the medians are:

- l11: 259.3 old against 135.6 new (0.52);
- s30: 128.2 against 84.1 (0.66);
- workload: 425.6 against 322.3 (0.76).

The conclusion is the same.

## Tests

- **Rust:** `CARGO_INCREMENTAL=0 cargo test --locked --no-fail-fast -p urbudget-core -p
  urbudget-services`. 1,513 passed, 2 failed, 3 ignored, in 21 test binaries.
  - The 2 failures are the expected ones:
    `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`
    and `search::intents::tests::every_locale_has_phrases_for_every_intent`.
  - `urbudget-core`'s library has 1,077 passed, the new test among them, and the widget module 44.
  - `urbudget-services`' library has 349 passed.
- **Android:** `gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a`. 805 tests: 803
  passed, 1 failed, 1 skipped. The failure is the expected one,
  `StringResourcesTest.everyStringIsTranslated`. The engine library was rebuilt from this branch
  for the run.
- **iOS:** runs in GitHub CI. Not built here.
