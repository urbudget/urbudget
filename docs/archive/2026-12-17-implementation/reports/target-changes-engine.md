# Report · Target changes from a later month, engine (Request 59)

[Contract](../../../plans/2026-12-17-implementation/target-changes.md) · [Inventory](../inventory/target-changes-engine.md) · Fixture
[`shared/fixtures/target-changes.json`](../../../../shared/fixtures/target-changes.json)

The engine half of Request 59: a category's target can change from a later month without touching
earlier months. The shapes are the contract's, unchanged: `targetChanges` (`from`, `target`,
`goal`), `CategorySummary.targetChange`, and the `setTargetChange` / `removeTargetChange` workflow
actions. Ordinary budgets stay at schema 2 / protocol 3.

## What changed

- **`crates/urbudget-core/src/target_changes.rs`** (new), modelled on F11's
  `forecast_treatment.rs`:
  - `for_month(&Category, month) -> Cow<Category>` (re-exported as `targets::for_month`): the
    category with `target` and `goal` replaced by the version in effect in `month` (a `YYYY-MM`, or
    a date in it). Borrowed when the base applies. The owned version carries no `targetChanges`,
    so reading it again for any month is free and gives itself; it is a view, never stored.
  - `changes(c)`: the valid changes, sorted. Empty when the category has no ordinary target
    (`ordinary`: an amount or a goal, not `LOAN`, not a card payment category). Malformed entries
    are skipped one by one, as if they weren't there: a `from` that isn't a real `YYYY-MM`, a
    `target` outside 0…MAX_AMOUNT, a `goal` that isn't an object, is of a kind other than
    `NEED`/`MF`/`TB`/`TBD`/`DEBT` (so `LOAN` too), or whose fields `validate_goal` refuses. Of two
    valid entries for one month, the first stored is read. A goal without `goal_type` reads as
    Monthly savings builder, as `funding.rs` reads a base goal without one.
  - A change's goal is read with `goal_creation_month` = `{from}-01` whatever is stored.
  - `Versions`: a category's versions worked out once, for the engine's walk over many months.
  - `set` / `remove`: the two actions (below). `in_effect`, `base_start`, `apply` support them.
- **Month rows** (`domain.rs`): `CategorySummary.target_change: Option<TargetChange>`, serialized
  `targetChange: {from, target, goal}` (camelCase; `goal` absent for a plain amount; the whole
  field absent when the base applies).
- **Month calculation** (`engine.rs`): `Versions::of` for every category once; each month's row is
  computed from `in_month` (the version and its change). Every read of the category in the row
  (funding, balance target, payment balance, snooze, `target_due`, linked loans) sees the version.
  The refill history (`retain_target_history`) now also looks at every change's goal.
- **`targets.rs`**: `funding_with_available`, `weekly_funding_checkpoints`, `due_date` and
  `target_due` resolve the month's version themselves, so every caller that passes a category and
  a month (Underfunded, Reduce Overfunding, the Forecast, the engine) gets the month's target even
  with the base category. For a version (no list) it costs one map lookup.
- **Actions** (`workflows.rs`, dispatched like `setForecastTreatment`):
  - `setTargetChange {categoryId, from, target, goal}`: `target` 1…MAX_AMOUNT; `goal` null (a
    plain amount) or an ordinary goal. A month not yet listed must be after the budget's current
    month (`engine::calculation_month`) and after the base's start month (its goal's
    `goal_creation_month`, when it has one). A listed month can always be replaced. Refused on a
    linked loan goal and on a category without an ordinary target. The engine sets
    `goal_creation_month`, keeps the list sorted, and keeps fields it doesn't know on a replaced
    entry.
  - `removeTargetChange {categoryId, from}`: removes that month; the last one removes the key. A
    month that isn't listed changes nothing (a removal that already synced in isn't an error).
- **Fixture** `shared/fixtures/target-changes.json`: nine cases with per-month rows as of
  18 Dec 2026 (see Tests).
- **Learn** (`guide/content.rs`): the target form's tour has a last stop `changes`, after `due`:
  what a change does, and that an older UrBudget shows the earlier target in those months.

## Read audit

Every read of `target`, `goal` and `goal_*` in `crates/urbudget-core/src` and
`crates/urbudget-services/src` outside tests, with what it does now. "Month" reads go through
`for_month` (or `Versions`); "base" reads are about the stored target itself.

### Month calculation

| File:line | Read | Now |
| --- | --- | --- |
| `engine.rs:209-211` | which goals refill (keep each month's closing Available) | every version's goal, the base's and each change's |
| `engine.rs:389` | the category for the month's row | `versions[c].in_month(cat, &m)`: the version and its change |
| `engine.rs:394-400` | card payment balance target (`target == 0` and no goal), `TB` balance target | the version (a payment category never has changes, so the base) |
| `engine.rs:403-407` | linked loan goal, `funding_with_available` | the version (a linked loan never has changes) |
| `engine.rs:411` | `undated_balance` | the version |
| `engine.rs:430` | snoozed this month | the version's `goal_snoozed_at`: a change snoozed in its month shows Snoozed |
| `engine.rs:461-463` | `target_due` | the version |
| `engine.rs` row | `targetChange` | the change in effect, or absent |
| `funding.rs:35, 266, 325-433, 504, 1052` | linked loan goals (`LOAN`), their snooze, planned loans' categories | unchanged: a linked loan goal ignores changes as a whole, and a change can't be `LOAN` |
| `targets.rs:113` `weekly_funding_checkpoints` | weekly target in a month | resolves `for_month(c, month)` first |
| `targets.rs:212` `funding_with_available` | every funding amount (needed, required, month target, period) | resolves `for_month(c, month)` first |
| `targets.rs:304` `due_date` | the month's due date (Underfunded order) | resolves `for_month(c, month)` first |
| `targets.rs:344` `target_due` | "needed by …" | resolves `for_month(c, month)` first |
| `targets.rs` `needed`, `needed_indexed`, `needed_indexed_at` | target need | through `funding_with_available` |
| `targets.rs:131` `undated_balance` | a `TB` goal | no month: callers pass the version (engine, Underfunded) |
| `targets.rs:37` `validate_goal` | the base goal's fields | unchanged (the base); also checks each change's goal when it is read |

### Quick Assign, Underfunded, Reduce Overfunding

| File:line | Read | Now |
| --- | --- | --- |
| `workflows.rs:130-131` `auto_assign_plan` | every option's category | the month's version for each selected category |
| `workflows.rs:138` | `explicit` (a card payment's own target) | the version (the base for payment categories) |
| `workflows.rs:148, 155-167` Reduce Overfunding | `target == 0`, then the smallest assignment meeting the target, unsnoozed | the month's version is the one unsnoozed and solved for |
| `workflows.rs:237-239` `underfunded_plan` | the selected categories | each one's version in the month |
| `workflows.rs:246, 291` | target need, `undated_balance` | the version |
| `workflows.rs:248-256` `target_priority` | goal kind, cadence and day for the funding order | the version's goal |
| `workflows.rs:282-284, 343-345` | card payment targets | the version (the base) |
| `workflows.rs:305` | weekly checkpoints | the version |
| `quick_assign.rs` | Underfunded preview and commit check | through `workflows` and the month rows |

### Forecast and F11

| File:line | Read | Now |
| --- | --- | --- |
| `ahead.rs:297-304` `bill` | which targets are bills (dated needs) | per version |
| `ahead.rs:308-317` | the everyday estimate's target spending and the F11 contributions; which categories' history counts as bills | this month's version (the everyday figure is one a month) |
| `ahead.rs:318-338` | each forecast month's bill: kind, creation month, snooze, due date, amount | that month's version: January 2027 asks for the change's amount; a month whose version is spread has no bill |
| `forecast_treatment.rs:90-120` `shape`, `monthly`, `contribution` | the target's shape and monthly amount | callers pass the version |
| `forecast_treatment.rs:245` `set` (`setForecastTreatment`) | whether a choice applies now | the version in the budget's current month |
| `forecast_treatment.rs:348-376` `read` (`forecastTreatment`) | the editor's read, the draft and `stale` | today's version; a draft stands for today's target and carries no later changes |
| `forecast_treatment.rs:262` `after_merge` | a stale choice after sync | unchanged (the merged base) |

### Widgets, search, attention, guide

| File:line | Read | Now |
| --- | --- | --- |
| `widgets.rs:523` | a saving target (`TB`/`TBD`) keeps a category out of everyday | this month's version |
| `widgets.rs` categories, bills, nudges | needed, progress, target amounts | from the month rows |
| `attention.rs:444-450` | underfunded and overspent | from the month rows |
| `search/answers.rs:560-563` | whether "Target" is offered for the viewed month | the viewed month's version |
| `search/run.rs:683` | the Target link of a category hit | unchanged: no target read |
| `guide.rs:539-541` "yearly" tip | a category with no target this month | this month's version |
| `guide/explain.rs:163-186` | what a category needs, funded or not | from the month row |
| `guide/practice.rs:106-115` | the practice "target" task (a yearly or dated target) | any version: the base or a change |

### Loans, category replace, sync

| File:line | Read | Now |
| --- | --- | --- |
| `loan_views.rs:364-371` `CategoryView` | the planner's category target and kind | the version on the planner's day |
| `loan_views.rs:386-393` `FundingChange` | the ordinary target a loan goal replaces | the version on the planner's day |
| `loan_views.rs:282` `goal_members` | `LOAN` members | unchanged |
| `loan_writes.rs:566-580` `apply_funding` | linking a loan replaces the target with `LOAN` | also removes `targetChanges` (they'd be ignored, and would come back if the goal were later removed) |
| `loan_writes.rs:537` `goal_members` | `LOAN` members | unchanged |
| `loan_records.rs:776-780` | a `LOAN` goal's amount must be 0 | unchanged |
| `category_replace.rs:164-170` `target_of` | whether the replacement has a target | unchanged (the base: having a target is the same in every month) |
| `category_replace.rs:339-350` | moving funded loans onto a replacement with its own target | its goal becomes `LOAN` and `targetChanges` goes with the replaced target. The deleted category's own target and changes go with it, as its goal does. |
| `sync_merge.rs:159, 508` | category fields merge one by one; F11 shown by name | `targetChanges` is one field, like F11 (see Sync) |
| `sync_merge/funding.rs:149-157` `align` | a funding choice puts the chosen side's target back | `targetChanges` with `goal` and `target`, as one unit |
| `sync_merge/funding.rs:45-88, 130` | `LOAN` members | unchanged |

### Imports, exports, Fresh Start, setup

| File:line | Read | Now |
| --- | --- | --- |
| `ynab.rs:381-388` import | YNAB's goal fields into `target` and `goal` | unchanged (the base) |
| `import_sync.rs` refresh | three-way merge of each category's fields | unchanged code: a refresh that brings a new base keeps `targetChanges` added here (tested) |
| `ynab.rs:703-716` | YNAB's own month figures for the import audit | unchanged (YNAB's data) |
| `ynab.rs:877` `export_plan`, `export_register`, `store.rs:2358` `export_ynab` | the YNAB export | unchanged: Plan.csv and Register.csv have no goal fields (YNAB's format has none); `UrBudget.json` beside them keeps `targetChanges` |
| `fresh_start.rs:48` | copies categories, dropping `source` | unchanged: keeps `targetChanges` (tested) |
| `setup.rs:173`, `budget_templates.rs` | a new budget's targets | unchanged (they write a base; a new budget has no changes) |
| `domain.rs:241-250` `validate` | base target range, goal fields, numeric allowance | unchanged: changes never make a budget invalid, they are skipped |
| `format.rs:106` | `LOAN` raises the schema | unchanged: `targetChanges` is advisory and never raises it |

### Assistant (`crates/urbudget-services`)

| File:line | Read | Now |
| --- | --- | --- |
| `assistant/tools.rs:1109-1112` `get_month` | the month's target | the month's version |
| `assistant/tools.rs:1871-1893` `get_setup` | each category's target and goal | the base, plus `targetChanges: [{from, target}]` when it has any |
| `assistant/workbook.rs:537` | the month sheet's Target column | the month's version |
| `assistant/proposals.rs:958-1001` `CategoryOp::Target` | setting or removing a target | removing also removes `targetChanges`; setting in a month whose target is a change edits that change (`setTargetChange` on its month), as the apps' editors do; otherwise the base |
| `cloud/sync.rs`, `runtime.rs` | `LOAN` fixtures in tests | unchanged |

## Sync

`targetChanges` merges as the category's other extras do (F11's path): one field beside `target`
and `goal`. A device that adds or removes a change while the other edits the base (or anything
else) merges without a question. Two devices that each change the list differently (two different
months added, say) both changed that field, so it is one conflict, `category/<id>/targetChanges`,
whose answer takes one side's whole list. The conflict shows each side's list as stored.

**Known limit (kept by the lead's decision, as F11 does).** Two devices that add different months
before syncing get a question, not both months. That is rare, and it is a question, never a silent
loss. A merge by month would need removals tracked month by month (a removed month and a month the
other device never had look the same in a three-way merge of lists), so it isn't built.

## Tests

New tests, each for a behaviour above. Amounts in cents.

`crates/urbudget-core/src/target_changes/tests.rs`:

- `the_shared_fixture_holds_month_by_month`: replays `shared/fixtures/target-changes.json`.
  Nine cases (rentRises, twoChanges, byDateToMonthly, weeklyAmount, snoozedChange, removedBase,
  malformed, untypedGoal, loanGoalChange). Each month's row is checked for the target shown, the
  change's `from`, needed, funded and indicator, plus `for_month` agreeing with the row, the
  version's `goal_creation_month`, and the whole history agreeing with the single month.
- `a_month_row_carries_the_change_only_in_its_months`: December has no `targetChange`; January's
  JSON is exact.
- `for_month_reads_the_version_in_effect_and_borrows_the_base`.
- `set_adds_a_later_month_sorted_with_its_creation_month`: also checks schema 2.
- `set_refuses_a_new_month_not_after_today_or_the_base_start`.
- `the_change_in_effect_can_be_edited_once_its_month_has_come`: keeps unknown fields.
- `set_refuses_categories_without_an_ordinary_target_and_bad_values`: also checks that an untyped
  goal is accepted as MF.
- `remove_takes_one_change_and_the_key_with_the_last`.
- `an_older_app_keeps_the_list_and_removing_the_target_ignores_it`.
- `underfunded_and_reduce_overfunding_use_the_months_target`: Quick assign's Underfunded in
  January 2027 assigns 165,000 (adds 15,000), and its preview agrees. December adds nothing. Reduce
  Overfunding in February brings 200,000 down to 165,000.
- `a_snoozed_change_is_unsnoozed_only_for_reduce_overfunding`.
- `the_forecast_counts_each_months_target`: the January 2027 and February bills are -165,000. The
  everyday figure is December's 40,000 in December and January's 50,000 in January, and F11's read
  agrees. A change that makes rent a spread need drops its bills.
- `widgets_show_the_months_target`.
- `fresh_start_keeps_the_changes`.

Elsewhere:

- `sync_merge/feature_tests.rs` `target_changes_merge_as_a_category_extra`: two devices add
  different months, giving one conflict, and each answer takes that side's list. One device
  removes the only change while the other edits the base: both apply, no question, key gone. One
  device adds July while the other edits the base: both apply, and each month reads its own.
  Schema 2.
- `import_sync.rs` `a_refresh_that_replaces_the_base_target_keeps_later_changes`: a YNAB refresh
  with a new goal amount keeps the local list, with no conflicts.
- `loan_views/tests.rs` `setup_names_the_target_a_loan_goal_would_replace_and_every_member`: the
  planner names December's change as the target replaced, and saving removes the list.
- `category_replace/tests.rs`: relinking onto a replacement with its own target removes its list.
- `guide/content.rs` `form_tours_are_the_three_forms_with_few_stops_each`: the target tour's
  stops end with `changes`.
- `urbudget-services` `assistant/tools.rs`
  `a_target_change_in_effect_is_the_one_the_assistant_reads_and_sets`: `get_setup` lists the
  changes, `get_month` shows October's change, a proposal edits that change and leaves the base
  alone, and removing a target removes the list.

### Results

- Targeted runs: `cargo test -p urbudget-core --lib -- target_changes sync_merge::feature_tests::target_changes import_sync::tests::a_refresh_that_replaces_the_base category_replace::tests loan_views::tests::setup_names`
  passed 25 of 25. After the fixture's three added cases and the tour stop, `target_changes` and
  `guide::content::tests::form_tours` passed 16 of 16.
- Full run, `cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services`
  (CARGO_INCREMENTAL=0, 18 Dec 2026, load average 50–350): 1,558 passed, 4 failed, 4 ignored.
  - urbudget-core lib: 1,121 passed. The two expected failures until translation:
    `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`
    (the five new keys are among many already missing) and
    `search::intents::tests::every_locale_has_phrases_for_every_intent`. Every core integration
    test passed.
  - urbudget-services lib: 350 passed. One failure was mine:
    `a_target_change_in_effect_is_the_one_the_assistant_reads_and_sets` asserted that no row had
    target 400.00, but dining's own change starts in November, so 400.00 is its October target.
    The assertion now checks each row, and the rerun is below. The other,
    `search::tests::a_newer_request_supersedes_a_running_one`, waits at most 10 s for a
    background search load. It timed out under the machine's load; that code isn't touched here.
    Every services integration test passed.
- Rerun: `cargo test --locked -p urbudget-services --lib -- assistant::tools::tests::a_target_change assistant::tools::tests::categories_schedules search::tests::a_newer_request`
  passed 3 of 3, the search test included.

## Interpretations of the contract

- **Duplicates and malformed entries.** Malformed entries are dropped first, then the first valid
  entry for a month wins. A negative February entry stored before a valid one doesn't hide it
  (fixture `malformed`).
- **Goal kinds.** A change can be `NEED`, `MF`, `TB`, `TBD` or `DEBT`. With no `goal_type` it
  reads as `MF` (fixture `untypedGoal`). `LOAN` is malformed (fixture `loanGoalChange`).
- **Amounts.** A stored `target` of 0 is read (a goal kind that needs no amount). The action asks
  for a positive amount, as the contract says.
- **"After the budget's today"** is `engine::calculation_month`: `calculationAsOfMonth` when set,
  else today's month. **The base's start** is the month of the base goal's
  `goal_creation_month`. A base without one (a plain amount) has no start limit.
- **Removing a missing month** is a no-op, so a removal that already synced in isn't an error.
- **Today's version.** The Forecast's everyday figure, F11's read and set, the loan planner and
  the yearly-target tip read the version in effect today (or in the planner's month). Bills and
  each month's funding read each month's version.
- **Which writes drop the list.** Linking a loan goal and relinking a replacement remove
  `targetChanges` with the replaced target. Otherwise the list would be ignored, then apply again
  if the loan goal were later removed. The assistant's "remove target" removes it too, as the
  apps' Remove target does.
- **Sync** merges the list as one field, as F11 does (see Sync and its known limit).
- **YNAB export** has no goal fields, so there is nothing to write there. `UrBudget.json` keeps
  the list.
- **Leftover lists** (case 5 of the desktop's assumptions) are deleted by the apps when they save
  a fresh target. The engine has no target-save action of its own.
