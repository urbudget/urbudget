# Search UrBudget · Register and saved views contract

Request 57 · [Plan](../2026-12-17-app-wide-search.md) · [Engine contract](contract.md) · Matcher area: [inventory](inventory/matcher.md), [report](reports/matcher.md)

What the register on every client and global search's handoff to Transactions build against. The matcher agent owns it: the shared matcher (`crates/urbudget-core/src/search/{query,normalize,matcher}.rs`), the register reads, the desktop register and saved views. Every JSON key is camelCase.

## 1. Desktop: search's handoff to Transactions

Global search opens the register through one entry point, `desktop/src/registerHandoff.ts`. It never edits `Register.tsx`, `search.ts`, `savedViews.ts` or `SavedViewsButton.tsx`.

```ts
type RegisterHandoff =
  | { kind: "focus"; args: HandoffArgs & { transactionId: string } }   // transactions.focus
  | { kind: "query"; args: HandoffArgs };                               // transactions.query
type HandoffArgs = {           // the contract's DestinationArgs; other fields are ignored
  accountId?: string; transactionId?: string; lineKeys?: string[]; transactionIds?: string[];
  text?: string; filters?: HandoffChip[]; revision?: string;
};
openRegisterHandoff(handoff: RegisterHandoff, open: (accountId: string, filter: RegisterFilter) => void): void
registerHandoff(handoff: RegisterHandoff): { accountId: string; filter: RegisterFilter }   // the same, pure
```

`HandoffChip` is the engine's `FilterChip` (`dateRange`, `account`, `category`, `payeeIs`, `inflow`, `outflow`, `split`, `transfer`, `needsCategory`, `unapproved`, `flagged`). Pass the destination's `args` as the engine sent them. `open` is App.tsx's navigation: set the account, set the register filter, show the Transactions page (what `openFromReport` and `onOpenRegister` already do). A `needsCategory` chip on its own finds entries dated later and schedules too (the register chip's meaning, section 2); a Needs-a-category count's destination carries its ids, or a `dateRange` ending on its day, so it opens exactly the count. `transactions.needsCategory` (the attention answer's group and Go to's) carries `to`, the day the shared set counts through; the desktop opens it as Budget's notice does (`needsCategoryOn`: the chip through that day, entered only).

**`focus`**: inspection only. The register opens on `accountId` (all accounts when absent), scrolls the receipt into view, highlights it for a moment and expands `lineKeys`. It never selects the row, starts bulk selection, moves keyboard focus into an editor or opens one. A receipt that is no longer there (or not on that account's side) shows the **missing** state, never a different row.

**`query`**: a temporary register view. The rule for its members:

1. **Ids win.** When `transactionIds` is present (an answer's contributions, `lineKeys` its contributing lines), the members are those ids; `text` and `filters` only narrow within them. An answer can never widen into a filter query. An explicit `transactionIds: []` is an empty view, whatever else the destination carries.
2. Without ids, the members are what `text` and `filters` match through the shared matcher (See all).
3. With no ids, no text and no filters, it is an **empty** view, never the whole register. (Rust leaves an empty list out of the JSON, so this is how a destination with no contributions reads; the engine sends `transactionIds: []` explicitly for zero contributions and no filters with an answer's ids.)

The temporary view is never restored (leaving the page, changing account or reopening the app drops it) and never saved: **Save view** refuses a list of ids and says why. A view built from text and chips only can be saved as an ordinary query.

**Filter states**, each distinct on screen: **missing** (a focused or listed receipt is gone), **loading** (the matcher's index for this revision isn't ready; no rows are shown as matches), **empty** (no matches), **stale** (an inline edit changed the budget since the matches were read: the scroll anchor stays, amounts the edit could change are withheld, bulk actions and export are suspended until the refreshed matches arrive). Export's scope follows the existing filtered-state checks, so a temporary view exports only its members.

As built on the desktop (`Register.tsx`, `useRegisterMatch.ts`): **loading** shows the shared slow spinner with "Finding matching transactions…" in place of the empty message; **stale** keeps the rows and the selection, hides the bulk bar (and its totals), disables export, and marks the count busy ("Counting matches…" once slow); **missing** is a status line beside the count ("This transaction is no longer in this register.", or how many of a temporary view's ids are gone); **empty** is "No transactions match these filters." The temporary view shows a "Search results" pill that takes it away, hides the starting balance and upcoming entries, and Save view answers "A view keeps filters, not a list of transactions from search."

## 2. Query: the wire form

`search::query::Query` is what the register's search field and chips hold, and what a schema 2 saved view keeps as `query`.

```text
Query { text: string, terms: Term[], dates?: { preset, from?, to? } }
```

- `text` is the search field as typed. The core reads it: every unquoted word matches in any order, folded (section 4 of the plan); "quoted text" is one phrase; `payee:`, `category:` (`cat:`), `account:` (`acct:`), `memo:`, `amount:` (`amt:`) and `is:` (`flag:`, `status:`) are optional shortcuts; an unknown prefix (`foo:bar`, `is:sparkly`) stays text. `>72.40`, `<50`, `>=`, `<=`, `≥`, `≤`, `=` are amount bounds. Words that read as an amount in the budget's format also match that amount.
- **Money back** (owner decision, 17 December). A receipt has two derived terms, the words its row's money-back label shows: **Reimbursed** on spending that has had money back, in full or in part, and **Reimbursement** on money in that pays something back (`reimburse::marks`: exactly the rows desktop `reimbursedOf`/`paysBack` and the phones' `Reimbursements` mark; only links that count, so a link to deleted spending or a transfer marks nothing, and schedules never have them). A typed word, phrase or text chip matches them as it matches a field: folded, anywhere in the word ("reimb" finds both kinds), together with words matching other fields. They are receipt fields: they hold for every line (a match names no line of its own) and on every side of the receipt, like its payee. A transaction that is both carries both words, though its row shows only Reimbursed. The words are the engine's `t!("Reimbursed")`, `t!("{amount} reimbursed")` (the part label, without its amount) and `t!("Reimbursement")` in the engine's language when the query runs, plus the English words in every language, as the field shortcuts above are English in every language. The cases are in `shared/fixtures/search-register.json` (the Wallet: a dinner paid back in full, a hotel paid back in part, the deposit that pays both, and rows that are neither). Where a phone's own filter still answers (iPhone when the matcher can't be asked, Android without register reads; since Android `13068650` search's focused receipt narrows through the shared matcher too, as every other register), each marked row carries the same words, the app's own labels and the English (`RegisterIndex.moneyBackWords` on both); the desktop has no own filter.
- `terms` (tagged by `field`). Terms on one field widen (Payee A or Payee B); different fields, the text and amount bounds narrow.

| `field` | Shape | Matches |
| --- | --- | --- |
| `text` | `{value}` | read like the search field |
| `payee` | `{value, exact?}` | `exact`: the stored spelling (a split's own payee, else the receipt's); otherwise folded contains, receipt or split payee |
| `memo` | `{value}` | receipt, split or receiving leg memo |
| `category` | `{value, id?, subcategory?, detail?}` | by id (`__rta` is Unassigned); `subcategory` `{mode:"none"}` No subcategory or `{mode:"id", id}` one child, absent for All; without id, a name containing `value`. `value` and `detail` only name the chip |
| `account` | `{value, id?}` | the receipt's account, a whole transfer's other account, or a split leg's |
| `amount` | `{op, value, scope?}` | `op` `=`, `>`, `<` (strict), `>=`, `<=` (inclusive); `value` integer hundredths, by magnitude on the register's side; `scope` `receipt` (default) or `split` (one line). Two bounds make Between |
| `flag` | `{value}` | a color, `any` or `none` |
| `status` | `{value}` | `uncleared`, `cleared`, `reconciled`, `unreconciled` |
| `approval` | `{value: "needed"}` | waiting for approval |
| `categorization` | `{value: "needed"}` | a line `ledger::needs_category` marks, on any date, schedules included (the desktop chip's meaning). A Needs-a-category count's list adds `dates: {preset: "custom", to: <day>}` and shows no schedules: exactly the engine's set (`shared/fixtures/needs-category.json`; desktop `needsCategoryOn`) |
| `kind` | `{value, scope?}` | `split` (more than one line), `transfer` (a transfer line), `inflow`, `outflow` (receipt, or `scope: "split"` a line) |

- `dates` presets: `thisMonth`, `lastMonth`, `last3`, `last6`, `last12`, `ytd`, `lastYear`, `all`, `custom` (`from`/`to` days or months, either open). Presets are worked out on the client's local day when the query runs, so they move with time.

**Sides and lines.** A receipt is read on the register's account side: its own account's (and its own for All accounts), a whole transfer's receiving side (its `transferStatus`, `transferSource` memo and flag, the amount negated), or the side of split legs reaching that account (one line per leg, each leg with its own memo, flag and clearing; the side's amount is their net). Receipt fields (payee, memo, date, account, receipt amount, flag, clearing, approval) count for every line; a line's payee, memo, category, subcategory, amount and transfer account must match on one line together. Matched lines are `{transaction id}:{ordinal}`, as `spending::Line::line_key`.

**An account named on All accounts.** A query on All accounts that names an account (an `account` term with or without an id, typed `account:` included) also reads a receipt on that account's side when its own side doesn't match, and its matched lines are that side's: `account:Savings Reserve` gives the movement with `legs:1`, its 30 leg. `receivingRows` stays 0 on All accounts. A word alone, with no account named, still reads only the receipt's own side.

## 3. Register reads

One prepared index per budget revision; a query per keystroke reads it without copying the ledger.

| Method | Params | Returns |
| --- | --- | --- |
| `register_prepare` | phones `expectedToken?`; desktop `patch?` | `{handle, revision, count, ids, schedules}` |
| `register_query` | `handle`, `query: Query`, `account` (`""` all accounts), `today` (`YYYY-MM-DD`, local) | `RegisterMatches` |
| `register_release` | `handle` | `null` |

```text
RegisterMatches {
  handle, count,             // matching receipts
  receivingRows,             // matched legs on split-leg sides (the desktop's own rows for them)
  members,                   // base64 bitset, LSB first per byte: bit i = ids[i] from prepare
  lines: { [index]: ordinal[] },          // only receipts that matched on some lines
  scheduleCount, scheduleMembers, scheduleLines   // the same for schedules' next occurrences
}
```

- **Phones** call them through `Runtime::dispatch` (`urbudget_service` on iOS, `NativeBridge.service` on Android); all three are in the dispatcher's independent branch. `register_prepare` reads `Store::working_copy(expectedToken)` and releases the store lock before indexing. No FFI change: the FFI crates pass any method through.
- **Desktop** invokes Tauri commands of the same names. `register_prepare` goes through the bridge queue (it reads `Store::snapshot_draft(patch)`, ordered with draft writes); `register_query` and `register_release` are their own invocations, outside the queue.
- **Handles.** `ids` and `schedules` come once per prepare, in index order; every reply's bitset is over them. A handle stays valid until released or until four newer ones exist (the oldest goes first), so a register keeps querying the previous revision while the next prepares, then releases it. An unknown handle is `REGISTER_NO_INDEX:` (prepare again); a query that doesn't parse is `REGISTER_BAD_QUERY:`.
- **Performance.** Targets on the 50,000-transaction search workload (`urbudget_core::test_support::search_workload`), host: prepare under 1.5 s, query p95 under 16 ms in the core. Measured figures are in the report.

## 4. Saved views schema 2

The saved-view list stays version 1 (`{version: 1, views: [...]}`). Schema 1 views are read as they are and never rewritten; a client converts them to a query in memory, keeping their inclusive bounds, presets, fixed dates and order. A view created or edited from this release is written as schema 2:

```json
{"account":"","budget":"b1","id":"v1","name":"Market runs","order":{"desc":true,"key":"date"},"query":{"dates":{"preset":"lastMonth"},"terms":[{"field":"payee","value":"Maple Market"}],"text":"apples"},"schema":2}
```

- Top level: `id`, `name`, `schema: 2`, `budget`, `account` (`""` for all accounts, else an account id), `query` (section 2), `order` `{key, desc}`. No `predicates`, so earlier builds keep it as an unreadable view instead of rewriting it.
- `order.key`: `date`, `amount` (signed, ascending puts the largest outflow first), `payee`, and the desktop's other columns `account`, `category`, `flag`, `memo`, `outflow`, `inflow`. Phones write newest as `{date, desc: true}`, oldest `{date, desc: false}`, amount `{amount, desc: false}`, payee `{payee, desc: false}`; a key a client doesn't sort by opens newest first and is written back unchanged.
- Unknown fields of a view are kept as found, at every level, when a client writes it back.
- **Bytes.** Compact JSON with object keys sorted by code point at every level, as above: `JSON.stringify` of sorted objects, `JSONSerialization` with `.sortedKeys` and `.withoutEscapingSlashes`, Kotlin writing a sorted map. Non-ASCII text and `/` are written as they are; `"` and `\` are escaped; a control character is written as `JSON.stringify` does (`\b \f \n \r \t`, others `\u00xx` lowercase). Amounts are integers. `dates` is left out for all dates (a schema 1 `{"preset":"all"}` reads as no dates).
- **The fixture** `shared/fixtures/saved-views-v2.json` (made by a Python script, independent of every client): `views` are written from `view` (keys deliberately unsorted) to `bytes` exactly, and `bytes` read and written back unchanged give `bytes`; `schema1.stored` is a list an earlier build wrote, `schema1.reads` what each view reads as, `schema1.afterSave` the list after saving the first example (every schema 1 view's bytes unchanged), `schema1.renamed` view s2 after a rename (schema 2 now); `newer.stored` holds a schema 3 view that is listed and written back as found. Desktop: `savedViewsSchema2.test.tsx`.
- **Written as schema 2** when a view is saved, updated, renamed or repaired. Until then a schema 1 view is written back as it was read, whatever else in the list changes.
- A schema a client doesn't know is listed with a line saying a newer UrBudget saved it, and opening it offers no repair. (Desktop: the menu item reads "{name} (saved by a newer UrBudget)"; choosing it says "A newer version of UrBudget saved it. Update UrBudget to open it." with Cancel and Delete view only.) Repair is offered only for schema 1 and 2 problems the client understands (a deleted account, category or subcategory). A view whose query, dates or chips carry fields the client doesn't know, or a chip of a kind it doesn't know, is a newer UrBudget's view too: listed the same way, never sent to the matcher and never rewritten.
- **Downgrade.** An earlier build lists a schema 2 view and asks to repair it (its `predicates` are missing), and can't rewrite it, as its schema is newer than the one it writes; when it writes the list for other reasons, the schema 2 view's object is kept as parsed, so its bytes and meaning survive. Desktop checks this with the earlier release's decoder copied into `savedViewsBase.fixture.ts`.
