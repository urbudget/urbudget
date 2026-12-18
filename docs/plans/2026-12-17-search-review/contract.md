# Search UrBudget · Engine contract

Request 57 · [Plan](../2026-12-17-app-wide-search.md) · [Tracker](tracker.md) · Rust types: [`search/contract.rs`](../../../crates/urbudget-core/src/search/contract.rs), [`search/registry.rs`](../../../crates/urbudget-core/src/search/registry.rs) · Registry export: [`shared/fixtures/search-destinations.json`](../../../shared/fixtures/search-destinations.json)

This is what the desktop, iOS and Android search interfaces build against. The Rust types are the source of truth; every JSON key is camelCase. Contract version **2** (`CONTRACT_VERSION`; see the change list at the end). The matcher agent's `ResolvedQuery` (transaction membership, amounts, saved views) plugs in behind this contract without changing its shapes; until it merges an adapter stands in, named below. The shared-reads agent's attention read and Needs-a-category set are merged and used directly (section 6).

## 1. Calls

The same method names and parameters on every client. Phones call them through `Runtime::dispatch` (`urbudget_service` on iOS, `NativeBridge.service` on Android): every `search_*` method is in the dispatcher's independent branch and never waits for the command queue. Desktop calls Tauri commands of the same names (`invoke("search_query", {...})`, argument names as below).

| Method | Params | Returns | Notes |
| --- | --- | --- | --- |
| `search_open` | `contract: 2`, `context: SearchContext`, `sources?: ClientSources`, desktop `patch?: Patch`, phones `expectedToken?: string`, `budget?: Budget` (a practice budget that lives only in the client) | `Opened` | Prepares a session for `context.scene`, replacing that scene's previous one. With `access: practice` and `budget`, that budget is indexed and nothing is read from the store; without `budget`, the practice budget is the open one (the desktop keeps it in the library) and is read as for `open`. A `sources.attention` that fails `ClientAttentionState::validate` is refused. **Desktop: run it through the bridge queue** (it reads `Store::snapshot_draft(patch)`, so it must be ordered with draft writes). Phones read `Store::working_copy(expectedToken)`. The store lock is released before indexing; the index is published only if the session still wants that budget identity. App and Learn answer at once; the budget source reports `loading` until its index is ready. |
| `search_query` | `context: SearchContext`, `request: SearchRequest` | `SearchPage` | Independent of the save queue on desktop (its own invocation) and of the command lock on phones. Never copies the ledger. A newer request in the same session supersedes an older running one (its page comes back with `superseded: true`, or `SEARCH_STALE_REQUEST:` if it arrives after). |
| `search_refresh` | `session`, `context`, `patch?: Patch` (records changed since the prepared revision), `baseToken?: string` (the token the patch is relative to), desktop `draftPatch?: Patch` (through the bridge queue), phones `expectedToken?`, `budget?` (as for `search_open`) | `Opened` | After an edit, undo, import or sync. With `patch` and a `baseToken` equal to the prepared token, only the changed records are reindexed and cached answers dropped. Otherwise (a revision gap, or no patch) the session reads one new copy (desktop: `snapshot_draft(draftPatch)`) and the index takes what differs from it (`Patch::diff`), off the caller's thread; a renamed account, category or other extras record reindexes the whole budget. A new `contextKey` comes back. |
| `search_sources` | `session`, `sources: ClientSources` | `{contextKey}` | `{savedViews: [{id, name, account?, broken}], attention?: ClientAttentionState}`. Replaces the previous ones. The attention summary is the attention read's own type (`attention::ClientAttentionState`), carrying only a client's own groups: `{profileId, budgetId, sourceRevision, asOf, groups: [{kind, availability, count?, destination, handle}]}` with `kind` one of `syncReview`, `importReview`, `savedViewRepair`, `bankMessages`, each once, handles and keys at most 128 characters, no count when `unavailable` or `unsupported`. One that fails `validate()` is refused (the session keeps the earlier sources) rather than read as all clear. The budget's groups are computed in Rust. `contextKey` is the one of the session's last open or refresh. |
| `search_resolve` | `session`, `context`, `destination: SearchDestination` | `Resolved` | Revalidation at selection: access, budget identity, capability and record ids against the current saved revision. Open only when `valid`; otherwise refresh results in place. |
| `search_close` | `session` | `null` | Releases the index and all private state (lock, access loss, profile switch, budget close or replacement, memory pressure, 60 s in the background on phones). |
| `search_registry` | `platform` | `Export` | The registry and English aliases, as in `shared/fixtures/search-destinations.json`: every platform's entries, each naming the platforms that offer it. No budget needed. |

```text
Opened   { session, contextKey, languageEpoch, budget: SourceState }
Resolved { valid: bool, destination: SearchDestination, reason?: "access" | "budget" | "missing" | "capability" | "stale" }
```

**Error prefixes** (untranslated; match them): `SEARCH_NO_SESSION:` open a new session · `SEARCH_STALE_REQUEST:` drop the reply · `SEARCH_STALE_CONTEXT:` the context's budget identity differs from the prepared one, call `search_refresh` · `SEARCH_VERSION:` contract mismatch · `SEARCH_BAD_DESTINATION:` arguments don't fit the key's spec (a bug).

**Binding.** Every `SearchPage` carries `session`, `request`, `contextKey` and `languageEpoch`. Show a page only if all four are the ones of your latest request. A cursor is valid only with the same session, context key and text. A language change bumps `languageEpoch` and rebuilds the Learn and phrase catalogs; earlier replies are refused even after switching back.

## 2. Request types

`SearchContext` (one per request; its `key()` is the `contextKey`):

| Field | Meaning |
| --- | --- |
| `scene` | Scene, activity window or webview window id. One session each. |
| `profile` | Local profile id, `""` for the default. |
| `budget?` | `{id, token, draftGeneration}`: library id, committed save token, desktop's draft counter (phones send 0). Absent with no budget open. |
| `access` | `open`, `practice`, `updateRequired` (from `Listing.updateRequired`; no private rows, answers or calculations), `noBudget`. |
| `platform` | `desktop`, `ios`, `android`. |
| `capabilities` | From `registry::CAPABILITIES`: `assistant`, `cloudAccount`, `billing`, `bankSync`, `ibkr`, `updates`, `widgets`, `bankMessages`, `aiConnectors`. |
| `handlers` | `[{key, title?, breadcrumb?}]`: the destinations this client opens, with its own visible title in the UI language. Search shows these titles, never the registry's English ones. |
| `language` | UI language code captured with the request. |
| `attentionRevision?` | The `ClientAttentionState.sourceRevision` last sent. |
| `formatting` | `{dateFormat?, decimal?}` overrides; absent ones come from the budget. |
| `privacy` | `{hideAmounts}`. While true, rows carry no memo excerpt (only `matched: "memo"`). Amounts still match and are still returned: mask them yourself. |
| `calculation` | `CalculationContext` `{viewMonth, asOfMonth, asOfDate}`: the viewed month for category figures, the local day for relative dates and due windows. |
| `page` | `{page, accountId?, categoryId?}`: where search opened, for contextual suggestions and tie-breaking. |

`SearchRequest`: `session`, `request` (strictly increasing), `text`, `link?: QueryLink`, `scope` (`all`, `transactions`, `budget`, `goTo`, `learn`), `filters?: FilterChip[]`, `pageSize?`, `group?: GroupKind` (expand one group), `cursor?`.

`FilterChip` (tagged by `kind`): `dateRange {from, to}` inclusive days · `account {accountId}` · `category {categoryId, subcategoryId?, plain}` · `payeeIs {payee}` exact spelling · `inflow` · `outflow` · `split` · `transfer` · `needsCategory` · `unapproved` · `flagged`. *Adapter:* the matcher agent's `ResolvedQuery` carries the full filter model (receipt and split amounts, strict and inclusive bounds, status, flags); chips map onto it when it merges.

`QueryLink {intent, subject?, period?}`: a follow-up that runs as a query (a category's **Spending this month**). Typing the equivalent question resolves to the same link, so both give one answer from one read.

## 3. Page types

`SearchPage`: `contract`, `session`, `request`, `contextKey`, `languageEpoch`, `interpretation`, `best?: SearchHit`, `groups: Group[]`, `sources: SourceStatus[]`, `suggestions?: Suggestion[]`, `nextCursor?`, `superseded?`.

- **`interpretation`** `{intent?, subject?, period?, filters?, terms?, catalogVersion}`: what was understood. Show the resolved period's two endpoints.
- **`best`**: the best match. An `answer` row for a recognized question with one subject and a complete source; a `choices` row (its `choices` are rows) when the person must pick an account, receipt, category path, loan or holding; otherwise the top row. The rest of the results stay visible.
- **`groups`** in display order. Kinds: `payees`, `transactions`, `savedViews`, `categories`, `accounts`, `bills`, `loans`, `holdings`, `attention`, `goTo`, `learn`. In All each shows up to three rows after the best match (`more` says there are more; `total` when known). `total` counts every match of the group, a best match lifted out of it included: it is what the expanded group lists and See all opens, so show it as it is ("Show all N", "See all N"). A cursor's offset counts the same way. `seeAll` on Transactions is the temporary register view with the same scope. Each group has its own `state`.
- **`sources`**: `app`, `learn`, `budget`, `savedViews`, `attention`, each `loading`, `complete`, `partial` or `unavailable`. Distinguish loading, no matches and an unavailable source; never show an all-clear from a partial or unavailable source.
- **`suggestions`** (tagged by `kind`), never applied without a choice: `correction {text, replaces}` (typos only for longer names; never amounts or identifiers) · `period {period, phrase}` (`Maple last month` offers November 1–30) · `date {day, month, year?, phrase, dateFormat}` (`03/04` read in the budget's format, never a guessed year or swapped order) · `filter {chip, phrase}`.

`SearchHit`: `key` (`{kind}:{id}`, stable within a revision; Learn keys include the kind, so `term:unassigned` ≠ `lesson:unassigned`), `kind`, `reason` (`intent`, `filter`, `exact`, `prefix`, `words`, `alias`), `title`, `fields`, `answer?`, `choices?`, `destination?`, `related?`.

`HitFields` (ids and raw values only; format and mask on the client): `date`, `accountId`, `categoryId`, `subcategoryId`, `path` (group, category, child), `ordinal` (duplicate names), `amount` (hundredths, as the register shows it), `available`, `month`, `count`, `lines` (`[{lineKey, categoryId?, subcategoryId?, amount}]`), `matched` (`name`, `payee`, `memo`, `category`, `account`, `amount`, `date`, `note`, `text`), `excerpt` (only while amounts are visible), `inactive` (hidden, archived, closed, paused), `labels` (`section`, `status`, `flag`, `valuationDate`, `symbol`, `kind`...).

`Answer`: `intent`, `subject?`, `period?`, `asOf`, `figures: [{role, amount?, count?, date?, subject?, detail?}]`, `summary` (a sentence id), `transactions` (saved ids), `lines`, `partial?`. Figures come from the same read as the answer's destination. **Sentence ids** the client words in its own catalog:

| `summary` | Figures | Example English |
| --- | --- | --- |
| `spentAcross` | `spent`, `count` | 64.20 spent across 3 transactions |
| `availableIn` | `available`, `assigned`, `activity` (`month` on the period) | 135.80 available in December |
| `availableInParent` | same, subject a child | 40.00 available in Food & Drinks |
| `balanceOf` | `balance` | Checking: 1,000.00 |
| `payeeChoice` | `detail` = today's source (`savedDefault`, `history`, `none`); `subject` rows for the saved categories | Today Maple Market gets Groceries (its saved default). Its receipts were saved in Groceries and Household. |
| `refunds` | one `amount` row per credit, `subject` its category | 2 refunds this month |
| `billsDue` | `count`, `total`, rows per occurrence (`date`, `amount`, `subject`), `arrears` rows | 1 bill due 17–24 Dec |
| `shortBills` | `count`, rows (`short`, `date`, `subject`) | 1 bill is short |
| `noShortBills` | `count` = 0, complete source only | No short bills in the next 7 days |
| `linkedEntry` / `noLinkedEntry` | `date` (due date), `amount` | Rent on 1 Dec: linked entry · No linked entry found |
| `loanPayoff` | `date` (payoff), `count` (payments left), `amount` (regular monthly) | Paid off in March 2041, 172 payments |
| `planlessLoan` | `balance`, optional `estimate` date | No payoff plan: monthly requirement unavailable |
| `loanOwed` | per loan: `required`, `arrears`, `extra` | 1,200.00 due this month, 0 overdue, 100.00 optional extra |
| `holdingValue` | `value`, `date` (valuation day) | VTI in Brokerage A: 12,345.00 on 16 Dec |
| `attention` | `attention::attention`'s groups that aren't complete and empty, in its order: `role` = the group's `AttentionKind`, `count` (absent if unknown), `detail` = availability; a `related` per group (its role, its destination; a client group's with its `handle`). `partial` when a group isn't complete or the client summary is of another budget | 2 overspent · 1 overdue bill |
| `nothingNeedsAttention` | none; only when the attention read says all clear | Nothing needs attention |
| `availableIn` / `availableInParent` | also `target` and `removableSurplus` when the category has a target | |
| `howItAddsUp` | `carried`, `assigned`, `activity`, `available`, one `move` per itemized move (`detail` = its index in `moneyMoves`), `notItemized` for the rest | Carried 40.00 + assigned 200.00 − spent 63.20 = 176.80 |
| `cardPayment` | `available` (held for the card), `owed`, `short` | Visa: 120.00 set aside, 180.00 owed, 60.00 short |
| `shortBillsUnknown` | `count` = 0 while some bill's funding can't be worked out: never an all-clear | Some bills' funding can't be checked |
| `extraPayment` | `balance`, `regularMonthly` (with a plan) | Mortgage: 200,000.00 owed, 1,500.00 a month |
| `loanOwed` | `totalRequired`, `totalArrears`, `totalExtra`, then per loan `required`, `arrears`, `extra` (`subject` the loan), and `planless` (`amount` the balance) for a loan with no plan | |
| `billsDue` | rows `bill` (`date`, `amount`, `subject`) and `arrears` | |

`SearchDestination {key, args}`: `key` is a registered id; `args` (`DestinationArgs`) are typed: `accountId`, `categoryId`, `subcategoryId`, `group`, `month`, `from`, `to` (inclusive days), `transactionId`, `lineKeys`, `transactionIds` (present means authoritative: `[]` is an empty view; absent means no id restriction), `payee` (exact spelling), `scheduleId`, `dueDate`, `symbol`, `savedViewId`, `learnKind` + `learnId`, `anchor`, `handle` (a client attention group's), `filters`, `text`, `revision` (the token ids were read at). **Never route by a label, raw text or list position.**

`Related {role, destination?, link?, title?}`: a link under a row. Roles: `spendingThisMonth`, `howItAddsUp`, `activity`, `available`, `target`, `definition`, `lesson`, `payeeHistory`, `payeeRules`, `cardPayment`, `payCard`, `scenario`, `recordPayment`, `setUpPlan`, `schedule`, `occurrence`, `register`, `moves`, `shortBills`, `reimbursedBy`, `reimburses`, `explainCategory`, an attention group's kind (attention answers), and `answer`: on each row of a `choices` best match, the `QueryLink` that asks the same question about that row's subject (choosing it runs the link; nothing is guessed).

## 4. Destination registry

`registry::SPECS` holds every destination of the plan's coverage table: id, `group`, `area`, `kind` (`page`, `setting`, `action`, `filter`, `record`, `learn`), `platforms`, `capabilities`, `required` and `optional` args, English `title`, and `requiredOn` where one platform needs more than `required` (`registry::NEEDS_ON`; absent otherwise). Aliases in every language are in the phrase catalog. `registry::check` refuses a key it doesn't know and arguments its spec doesn't take.

- **Route test on each client.** Read `shared/fixtures/search-destinations.json`. For every destination whose `platforms` include yours: a handler exists, or the destination needs a capability your build lists as excluded (with the reason in the test). A missing handler fails the build. Add the fixture to your test bundle (`ios/project.yml` test resources, Android `src/test/resources` or a path read, desktop import).
- **Platform differences in the registry.** Android has no `payees.bankNames`, `export.ynabPlan` or `export.ynab`; `imports.bankMessages` is Android's alone. Desktop alone: `budget.hiddenGroup`, `settings.shortcuts`, `settings.resetLayout`, `settings.updates`, `settings.aiConnectors`. Phones alone: `settings.widgets`, `settings.dueWithin`, `learn.checkinReminder`, and (no desktop control, check S11) `accounts.reconciledConfirm`, `settings.flagNames`, `investments.pending`, `learn.milestones`. On the desktop, `budget.moves`, `budget.snooze` and `budget.forecastTreatment` need a `categoryId` (`requiredOn: {desktop: ["categoryId"]}`): search never offers them there by name alone, and `search_resolve` refuses them bare (`capability`). "Move funds" and "Move money" are the one key `budget.moveMoney`.
- **No budget.** `registry::WITHOUT_BUDGET` names what opens with no budget open, by platform (exported as `withoutBudget`; absent means it needs a budget everywhere): the library (`library.open`, `create`, `practice`, `trash`), Learn (`learn.home`, `startHere`, `item`), the app's settings `settings.theme`, `language`, `hideAmounts` and `feedback`, and on the desktop and Android the cloud account's `account.*` pages (on iPhone and iPad they're under More, in a budget). With `access: noBudget` Go to offers nothing else: typing "add" on Welcome offers no Add account, Add income or New group, and on iPhone and iPad no Devices. A client still sends only the handlers it can open.
- **Actions** (`kind: action`) open a reviewable form or picker; search never runs them, and existing confirmations and editor guards apply.
- **Records** (`kind: record`) are only reached from a row with their ids: `budget.category`, `budget.categoryActivity`, `budget.explain`, `budget.target`, `accounts.register`, `transactions.focus` (inspection only: scroll anchor, highlight, expanded lines; never bulk selection or an editor), `transactions.query` (temporary register view; `transactionIds` present are the whole membership and `filters` only narrow within them, `[]` is an empty view and never the whole register; an answer's "see these transactions" sends its exact ids, `[]` included, and no filters: `registry::contributions`), `payees.history` (exact payee), `schedules.template`, `schedules.occurrence`, `loans.details`, `investments.holding`, `transactions.savedView`.
- **Attention groups** open exactly their members, by the keys the shared-reads attention read names (`attention::destination`): the budget's own `budget.overspent` and `budget.underfunded` (`month`), `schedules.missed` (`scheduleId` or the loan's `accountId`), `loans.repairs`, `bills.funding` (`from`, `to`), `reports.forecast`, and the `transactions.needsCategory`, `transactions.unapproved` and `transactions.flagged` filters (`transactions.needsCategory` with `to`, the as-of day the group counts through, so its list is what was counted; Go to's carries the context's day too); a client's own groups `sync.review`, `imports.review`, `savedViews.repair` and Android's `bankMessages.pending` by the `handle` that client gave, revalidated by it on opening.
- **Learn items** open through `learn.item {learnKind, learnId}` with kinds `lesson`, `term`, `tour`, `form`, `task`. A preview never records progress, reveals a quiz answer or starts practice.

## 5. Privacy rules the engine applies

- Only the active budget is indexed. With `access` `updateRequired` or `noBudget`, a page has no budget rows, answers, calculations or attention groups: app destinations and Learn only. Searching never opens a writable store, writes, migrates or upgrades.
- **Allowlisted fields only** (`search::index`): transaction date, account, payee (receipt and split), memo (receipt, split and transfer-leg), amount, status, flag colour and approval; category, group and subcategory names (hidden categories and archived children included, marked inactive); account names, sections and notes; category notes; saved payee names; schedule payee, account, amount, frequency, next date and paused flag; loan accounts; holdings' visible name and symbol, account and valuation date; custom flag names; `moneyMoves` as typed records; `importedPayee` only for clients that show bank names (desktop and iOS). Never `source`, `sourceExport`, `bankImportIds`, raw bank or SMS payloads, assistant chats, backups, attachments, credentials, sync secrets, holdings' `conid`, `isin`, `figi` or `exchange`, or any other `extra` key.
- No network, assistant call, system indexing, disk history, analytics, sync or write. Raw queries and command arguments are never logged or put in errors.
- Hide amounts: memo excerpts are withheld (`matched: "memo"` only). Answers carry figures, never formatted prose, so the client masks them before first paint.

## 6. The other search agents' modules, called directly

The engine's stand-ins are gone since `36a028ca` (contract 2, no wire change):

| Read | Module | Where the engine uses it |
| --- | --- | --- |
| Transaction membership and matched lines | the matcher's `query::ResolvedQuery` and `matcher::RegisterIndex` | The Transactions group and See all. The text (a recognized question's subject words) and the chips become one query on All accounts, each receipt read from its own account, as the register reads it (desktop `registerHandoff.ts`'s mapping: a category chip's `plain` is No subcategory; `payeeIs` an exact payee; dates intersect). The session's index holds the matcher's index, refreshed per changed transaction. |
| Folding | the matcher's `normalize` (`normalize::discovery`: `fold` after `digits`, with punctuation as spaces) | Names, intent phrases, Learn text, corrections |
| Needs a category | `attention::needs_category` | The attention answer, and the `needsCategory` chip's membership: the matcher's `categorization: needed` term through the context's day, the same set (`search::tests::s04_attention_and_needs_a_category_come_from_the_shared_reads`, `…needs_a_category_counts_through_the_day_in_search_and_see_all`). Every `transactions.needsCategory` the engine gives carries that day as `to` (`…needs_a_category_opens_through_the_day_it_counts`) |
| Attention | `attention::{Availability, ClientAttentionState, ClientGroup, Kind}` re-exported as `contract::{Availability, ClientAttentionState, ClientAttentionGroup, AttentionKind}`; the answer is `attention::attention` | since `d57e08bf` |
| Subcategories | `subcategories::Index::line_child` | Spending answers' and Transactions rows' `subcategoryId` (since `45f2afbd`) |

**What See all sends.** `transactions.query {text, filters, revision}` opens exactly the group's receipts and lines in the register (`search::tests::the_transactions_group_is_what_see_all_opens`; on the 50,000-transaction workload, `examples/search_see_all`). `text` is what was typed, or a recognized question's subject words. `filters` are the request's chips, except that with `needsCategory` (or more than one `dateRange`) they carry one `dateRange` ending on the context's day, from the earliest entry: the register's own Needs-a-category chip finds later entries too.

## 7. Changes

The wire shapes above are stable. A change to one bumps `CONTRACT_VERSION`, adds a line here and is announced to the lead. The registry fixture is checked by `search::registry::tests::the_exported_registry_matches_the_shared_fixture`: a registry change that isn't exported (`UPDATE_FIXTURES=1`) fails the Rust build.

| Version | Commit | Change |
| --- | --- | --- |
| 1 | `4b4ab8d7` | First contract. |
| 2 | `e4066515` | (a) Attention aligned with the shared-reads attention read: `ClientAttentionState` is its type (`profileId`, typed `kind`, required `handle`, client groups only); `attention.group` and the `attentionKind` argument are replaced by one key per group (`budget.overspent`, `budget.underfunded`, `schedules.missed`, `loans.repairs`, `bills.funding`, `reports.forecast`, `sync.review`, `imports.review`, `savedViews.repair`, `bankMessages.pending`). (b) `DestinationArgs.transactionIds` is optional and serializes `[]` (the matcher's register contract `a992b6b9`, section 1): present ids are authoritative, `[]` an empty view; answers' contribution views carry exact ids and no filters (`search::registry::tests::an_answer_with_no_contributions_opens_an_empty_view`). |
| 2 (no wire change) | `d57e08bf` | The attention types are the attention read's (`pub use crate::attention::{…}`); same JSON. Services refuse a summary failing `validate()`. The attention answer is the read's groups; a missing client summary no longer withholds an all clear the read gives, a summary of another budget makes the answer partial. |
| 2 (no wire change) | `f9fe9cfa` | Section 1 says `contract: 2` and the optional `budget` (a practice budget that lives in the client); without it a practice budget is the open one. The services now answer `search_sources` with `{contextKey}`, take desktop's `search_refresh` `patch`, `baseToken` and `draftPatch` as written, and accept `search_registry`'s `platform`, as this section always said. Section 3 lists every sentence id and related role the engine emits. |
| 2 (no wire change) | `36a028ca`, `45f2afbd` | Section 6: global search on the matcher's modules. Same JSON; values change: the Transactions group lists the register's matches on All accounts (a receiving leg's memo and an imported payee no longer match there, as in the register); typed register syntax (`payee:`, quotes, `>20`, `is:split`) works in global search; `total` counts every match while only a page's rows are built; See all's `text` is a question's subject words, and with `needsCategory` its filters carry a `dateRange` ending on the context's day. `subcategoryId` on rows, lines and answers is the child the shared resolver gives (none for a reference that doesn't hold); children that can't be picked (shared ID, deleted parent) aren't offered; two same-named children both carry `ordinal`. |
| 2 (additive) | this branch, Request 57 follow-ups | The iPhone and Android columns' three engine findings (`reports/checks-engine.md`, "Follow-ups after the app columns"). (a) A group's `total` counts a best match lifted out of it, and a scope's cursor counts it before its offset (no row twice); clients show the total as it is. (b) `transactions.needsCategory` takes an optional `to`: the attention answer's carries the read's as-of day, Go to's the context's day. (c) `registry::WITHOUT_BUDGET` and the export's `withoutBudget`: with `access: noBudget` Go to offers only what opens without a budget. |
| 2 (additive) | Request 57 checks | The desktop column's three engine findings. (a) On All accounts, a query that names an account (an `account` chip or `account:` typed) also reads a receipt on that account's side when its own side doesn't match, so `account:Savings Reserve` finds the movement by its 30 leg's memo with `legs:1` as its line; a word alone still doesn't match a receiving leg on All accounts (register contract section 2). (b) "Did you mean" corrects only free words and keeps the rest of the text as typed (`account:Checking Mapel` → `account:Checking Maple`); filter chips come from free words only. (c) Section 4's platform changes and the registry's optional `requiredOn`. |
