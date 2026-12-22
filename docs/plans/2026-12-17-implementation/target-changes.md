# Target changes from a later month (Request 59)

Owner decision, 18 Dec 2026: build it for the December release ("In December").

## What people get

A category's target can change from a later month without touching earlier months. Rent is
$1,500 a month until December; from January it is $1,650. December keeps its $1,500 target
(nothing in it turns underfunded or overfunded), and January onward asks for $1,650. Several
changes can be planned ahead (January, then July). Once a change's month arrives, editing the
target in that month edits the change in effect, so earlier months keep what they had.

Request 58 (the Mac's start-month field) already lets a target *start* later; this is the other
half: an existing target that *changes* later.

## Storage (advisory, like F11's `forecastTreatment`)

A category may carry an optional `targetChanges` array next to its `target` and `goal`:

```json
"targetChanges": [
  { "from": "2027-01", "target": 165000,
    "goal": { "goal_type": "NEED", "goal_cadence": 1, "goal_cadence_frequency": 1,
              "goal_needs_whole_amount": true, "goal_creation_month": "2027-01-01" } }
]
```

- `from` is a month (`YYYY-MM`); `target` and `goal` have exactly the meaning the category's own
  `target` and `goal` have. A change's `goal.goal_creation_month` is always `{from}-01`, so a dated
  or weekly target counts from that month as a new one would.
- Kept sorted by `from`, one entry per month.
- **The base** (the category's own `target` and `goal`) applies from its start month until the
  first change; each change applies from its `from` until the next.
- No schema raise, no upgrade, no sync migration: ordinary budgets stay schema 2 / protocol 3.
  Older apps keep the key untouched on every edit (category extras round-trip) and show the base
  target in later months. The release notes and the editor say so in the F11 way ("an older
  UrBudget shows the earlier target in these months").
- **Ignored as a whole** when the category has no ordinary target: no `goal` and `target` 0, a
  linked loan goal (`LOAN`), or a credit card payment category's debt target. So removing the
  target on an older app removes it everywhere; a new app also deletes `targetChanges` when it
  removes a target.
- Malformed entries (bad month, negative amount, unknown goal type, a duplicate month) are
  ignored one by one; the rest apply.

## Engine

- `targets::for_month(category, month) -> Cow<Category>`: the category with `target` and `goal`
  replaced by the version in effect in `month` (borrowed when no change applies). Every read of a
  category's target for a month goes through it: the month calculation (`engine.rs`, `funding.rs`,
  `targets.rs`), Underfunded, Quick Assign and Reduce Overfunding (`workflows.rs`,
  `quick_assign.rs`), the Forecast (`ahead.rs`, `forecast_treatment.rs`), widgets, search answers
  and attention reads, the guide, loan views that read a category's target, category replace,
  Fresh Start, YNAB export and the assistant. Each read is listed in the engine report with what
  it does.
- **Month rows:** `CategorySummary.targetChange` (`{ from, target, goal }`, camelCase) is present
  when that month's target comes from a change, so the apps show the month's amount and type
  without working it out themselves.
- **Workflow actions** (as `setForecastTreatment`, through `workflows::apply`):
  - `setTargetChange { categoryId, from, target, goal }` adds the change at `from`, or replaces
    the one there. Adding a *new* month needs `from` after the current month (the budget's today)
    and after the base's start; replacing an existing month is allowed whenever it exists (that's
    how the change in effect is edited once its month has come). Refused for a category without an
    ordinary target or with a linked loan goal. The engine sets `goal_creation_month` itself and
    keeps the list sorted.
  - `removeTargetChange { categoryId, from }` removes one change; removing the last one deletes
    the key.
- **Sync:** merged as the category's other extras (F11's path), with a feature test of two
  devices adding different months and one removing.
- **YNAB:** export writes the version in effect in the current month into the goal fields; a
  refresh that replaces the base keeps later changes. Fresh Start keeps them.
- **Fixture:** `shared/fixtures/target-changes.json`: budgets and, per month from Nov 2026 to
  Mar 2027, the target in effect, needed, funded and indicator, for: monthly rent rising in
  January; two changes (January, July); a by-date target changed to monthly; a weekly target
  changed in amount; a change snoozed in its month; a removed base (changes ignored); malformed
  entries. The engine tests read it and so do the apps' tests.

## Apps (desktop, iPhone/iPad, Android): the target editor

- The editor opened on month M edits **the version in effect in M**. When that is a change, the
  editor says so ("From January 2027") above the fields, and its remove action removes only that
  change ("Remove this change"); the base and the other changes stay.
- **Changes ahead:** under the fields, each change after M as one line: "From February 2027:
  $1,650.00 each month" (the target's usual summary), opening it to edit, with remove.
- **"Change from a later month…"** (ordinary targets only; not on linked loan goals): the same
  fields, prefilled with the version in effect in M, and a **From** month (the month field from
  Request 58; default the month after the later of M and the current month; earlier months are
  refused with a plain message). Saving calls `setTargetChange`.
- Budget rows, the inspector and the category sheet show month M's target (`targetChange` on the
  month row when present). Statuses already come from the engine.
- **Remove target** (the whole target) also deletes `targetChanges`; when there are changes ahead
  its confirmation says how many go with it.
- A help line in the editor's help: what a change does, and that an older UrBudget shows the
  earlier target in those months.

## Checks

The fixture on every app; an older app's round trip (edit the base, add nothing, save: changes
kept; remove the target: changes ignored); undo; sync of two devices; a change whose month has
come, edited in that month; Arabic and large text in each editor; captures of the editor with
changes ahead on each app.
