# Search UrBudget · Final implementation plan

One implementation and one coordinated release · iOS and iPadOS, Android, desktop · 17 December 2026

[Opus 5.5 execution prompt](../archive/2026-12-17-app-wide-search-opus-5.5-prompt.md) · [Where to find Search](#3-where-to-find-search) · [Gemini and Opus review decisions](2026-12-17-search-review/README.md#second-review) · [Synthetic test budget](../../shared/fixtures/search-sample.json) · [Release checks](#7-one-implementation-and-release)

**One action from any browsing screen.** On desktop, click the pinned **Search UrBudget** field under the budget switcher or press **⌘K / Ctrl+K**. On iPhone and Android, tap the fixed magnifier in the top-right corner (top-left in Arabic). The field opens focused and ready to type. Search never requires returning to Budget or opening More.

**Search UrBudget** gives people one place to find a purchase, check a budget figure, jump to a tool or learn how it works. A person can start with “Groceries”, “How much did I spend on groceries?” or the name of a shop. Each path leads to the same underlying records, with the relevant explanation close at hand.

**Release scope.** Build on the finished December 2026 work and ship search in one subsequent coordinated release. The final review used `1253d9bc` as a reference. Verify changes since then at kickoff. Deliver all journeys in section 2 together. One shared Rust implementation interprets queries, ranks results, calculates answers and identifies their sources. Each client presents the same results through its native controls. Search works offline without an account. Platform-specific features appear only where the underlying feature exists.

**Consistency rule.** If search reports three transactions, opening the result must show those three transactions and explain which lines matched. Return restores the original task. This rule applies equally to keywords, filters, questions and related links.

## 1. Start with one receipt

Someone remembers spending 72.40 at Maple Market. They want to check which category they used, how much they have left for groceries and why those numbers differ. They shouldn't have to know which page to start on.

In the example budget, typing **Maple** returns two payees and three receipts. Maple Market ranks above Maple Market Express because it is the shorter prefix match. This is the same list on every client, shown here with amounts visible.

```text
Search UrBudget                                      Maple

Best match
  Maple Market                   Payee · 2 transactions    ›

Payees
  Maple Market Express                      1 transaction  ›

Transactions
  Maple Market                 12 Dec · Checking    −72.40
  Groceries 54.20  ·  Household 18.20                     ›

  Maple Market                  5 Dec · Checking    −20.00
  Groceries                                               ›

  Maple Market Express         28 Nov · Checking    −10.00
  Household                                               ›

  See all 3 matching transactions                         ›
```

Open the purchase to focus the original receipt and its split. Return to the same results and choose **Groceries** under the receipt, or search for it by name. Its result shows **135.80 available in December**, with separate ways to see activity or open **How it adds up**. Searching **what does available mean** surfaces the glossary definition and links to *Three numbers on every category*.

Use this example as the first end-to-end test on all three clients. With 200 assigned, no carry, the two December purchases above and a 10 grocery refund from a different payee, December grocery spending is **64.20**. The receipt still shows **72.40**. Selecting the exact Maple Market payee excludes Maple Market Express. Selecting Groceries and searching for soap gives **zero** matches because soap belongs to Household.

## 2. What people can find

These journeys define the release and its acceptance tests. The examples illustrate how people can move from a name or question to a useful answer, then to the records, tool or lesson behind it.

| Journey | Try typing | Result and destination |
| --- | --- | --- |
| Purchases and payees | `Maple`, `school shoes`, `72.40` | Show the payee, account, date, amount and matching category lines. Open an exact payee history or focus the receipt without entering edit mode. |
| Categories and targets | `Groceries`, `Everyday`, `rent target` | Show the category path, available money or remaining need for the labelled month. Open the group, category, subcategory activity or target. |
| Spending and reports | `How much on groceries last month?`, `where did my money go`, `net worth` | Show net spending with dates and refunds included. Open contributing lines, Spending by category or Net worth over time with the same period. |
| Categorization | `What would Maple get today and why?`, `Why was Maple put in Groceries?` | Compare the saved category with today's suggestion and its source. Historical rule decisions are not stored. Never attribute a past choice to today's rule. Link to Payees & rules. |
| Refunds and reimbursements | `Where did that refund go?` | Show matching credits and the affected categories. For a verified reimbursement, link both directions between the credit and original expense. |
| Accounts and cards | `Checking`, `Visa`, `Why is my card payment short?` | Open the account register or the card payment category. Offer its calculation and *Paying more than is set aside*. Ask which card when ambiguous. |
| Bills and schedules | `electricity`, `due next 7 days`, `Did I pay rent?` | Show recorded payments beside upcoming bills. Open the exact receipt, schedule or dated occurrence. Show whether the occurrence has a linked entry. Report its recorded clearing status separately. |
| Loans and holdings | `When will I finish my mortgage?`, `What do I owe this month?`, a ticker | Open the eligible loan's details and payoff estimate, tracked-loan comparison or a holding in the correct portfolio. Disambiguate accounts before showing an answer. |
| Review and check-in | `What needs attention?`, `needs a category`, `unapproved`, `flagged`, `weekly check-in` | Show separate counts for overspent categories, underfunded targets, overdue bills and transactions needing review. Each opens its own filtered list. Offer the weekly check-in. Keep Unassigned distinct from missing categories. |
| Filters and saved views | `splits`, `inflow`, `outflow`, or a saved view name | Open a temporary query or the named view with its own filters, dates and order. Prompt to repair a broken view. |
| Settings and devices | `backups`, `change language`, `sync`, `new phone` | Land at the relevant setting, system link, pairing instructions or *Several devices*. Distinguish backup history from retention settings. |
| Learning and practice | `split transaction`, `how do credit cards work`, `tour reports` | Show the definition, *Adding what you spend*, *Paying by card* or the Reports tour introduction. Practice starts only by explicit choice. |
| Actions | `reconcile`, `add expense`, `transfer`, `import statement` | Offer the eligible account picker, form or import start screen. Include related help such as *Checking against your bank*. Existing confirmations still apply. |
| Bank messages | `bank texts` | On Android, open Bank messages setup or the *Bank texts* lesson. On other platforms omit these destinations. Ordinary text matches remain available everywhere. |

### Destination coverage

Index the following destinations by their displayed names, familiar aliases and built-in questions. Opening an action takes the person to a reviewable screen. Search does not execute it.

| Area | Destinations and platform differences |
| --- | --- |
| Reports | Open Overview or one of the 15 [report views](../../desktop/src/Reports.tsx) by name or question. Spending by category, payee, over time and calendar. Income vs. spending, sources and In and out. Net worth over time and by account. Balance sheet. Investment performance, allocation and income and costs. Forecast balances and cash age. |
| Budget | Jump to a month, Unassigned (“Ready to Assign”), movement history, Move funds or Move money, Undo and Redo controls, Quick assign, reduce overfunding, snooze, new groups and categories, subcategory management or Forecast treatment in the target editor. On desktop expand the Hidden group. Route “Only use available money” to an eligible Underfunded selection. Both [iOS](../../ios/UrBudget/Screens/Budget/CategorySheet.swift) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/BudgetSheets.kt) offer **Only available money** when a single category qualifies. Respect each screen’s eligibility check. |
| Accounts | Add account, Close or Reopen, Confirm changes to reconciled entries in Edit account, card payments and schedules. “Add income” opens transaction entry for an inflow. “Transfer” opens the transfer payee choice. Desktop Scheduled opens the chosen account's list. |
| Loans | Payoff setup, Edit plan, Record payment, changes to monthly payments, one-off scenarios and loan comparison. For “extra payment” ask whether to try a scenario or record a payment. Open the existing planner or payment form. Never presume a separate extra-payment screen. |
| Payees and investments | Payee rules, displayed bank descriptors where available, custom flag names and their editor, account and category notes, holdings by visible name or symbol, currency balances and pending investment activity. Omit hidden exchange codes and identifiers. Android has no bank-name destination in the reviewed build. |
| Imports and connections | Import a bank file or Import bank file, Bank sync or Bank connections, SimpleFIN, Interactive Brokers (“Investments” on desktop), YNAB file and account import and sync conflicts. Open setup or review without connecting. |
| Account & sync | Devices, recovery, Move to the new sync, account settings and deletion guidance. Billing aliases include Plan, Manage account and Manage subscription. A bare “Plan” offers eligible billing, payoff and export destinations separately. |
| Library and data | Budget library (“Budgets” or “Switch budget” on desktop), create, practice, Start over or Make a fresh start, trash and restore. Search backup, retention, register, report, Plan, YNAB and full-budget export controls by capability. Omit Plan and YNAB-format export on Android. Backup history is in the phone library. Keep other budgets' names and contents there. |
| App settings | Theme, currency, number and date formats, Privacy & data → Hide amounts in the app, feedback, Assistant and its settings. Desktop also includes keyboard shortcuts, reset layout, supported update controls and AI connectors. Phones include widgets, Due within for short-bill warnings (3, 7 or 14 days) and the check-in reminder inside Learn. |
| Learn and help | Start here (“getting started”), lessons, glossary, practice tasks, page and form tours, first-month milestones and weekly check-in. Include the subcategory and loan content from the integrated catalog. Form tours respect editor guards. External links require a deliberate tap. |

### One experience for keywords and questions

A question uses the same filters, results and **Related** links as a keyword search. When the meaning is clear, put the answer in the best-match position. Show the subject, period, short answer and a primary link to the evidence. If a person must choose between accounts or receipts, show the choices in that position and keep the rest of the results visible.

For example, with December 2026 open, **Groceries** shows **135.80 available**. Choosing **Spending this month** or typing **How much did I spend on groceries in December 2026?** shows **64.20 spent across 3 transactions**. Both paths open the same two purchases and refund. **How it adds up** explains the available balance. **What does Available mean?** opens the definition and lesson. Back returns to the same search, including the month.

## 3. Where to find Search

**One action means ready to type.** Measure from the current screen, including after scrolling. The first click, tap or shortcut puts the caret in the field. Show the software keyboard on touch devices unless a hardware keyboard is attached. No second tap, menu, tab change or scroll to the top.

### Desktop

Pin a field-shaped button in the **leading sidebar, directly below the budget switcher and above Budget**. On collapse it becomes a centred magnifier in the 52 px rail. Keep both variants outside the scrolling pages and accounts list. In Arabic the sidebar moves to the right. Include the accelerator in the field when space permits and in the accessible description and tooltip at all widths.

```text
Expanded sidebar                Collapsed
┌──────────────────────────┐    ┌────┐
│ Household           ▾  ◧ │    │ H  │    Budget switcher
│                          │    │ ◧  │    Sidebar toggle
│ [⌕ Search UrBudget  ⌘K]  │    │ ⌕  │    Fixed entry
├──────────────────────────┤    ├────┤
│ Budget                   │    │ …  │    Pages and accounts scroll
│ Reports                  │    │    │
```

Clicking either control or pressing **⌘K** on Mac or **Ctrl+K** on Windows and Linux opens one dialog centred horizontally near the top of the window. Its first row is the live input. The sidebar control is only the launcher. With a side-by-side assistant or a narrow window it stays reachable. Where the sidebar is absent, add a fixed top row with the same labelled control on first run and in the empty library. Follow [WindowControls](../../desktop/src/WindowControls.tsx). On Windows place the row below the custom title bar. On macOS place it inside the custom bar, clear of the window buttons and draggable areas. Linux keeps its system title bar with Search in the first app row below it. Welcome inside the normal shell uses its existing sidebar. Never render both launchers.

Preserve **⌘/Ctrl+B** for sidebar collapse and **⌘/Ctrl+J** for Assistant. **⌘/Ctrl+F** and **/** keep their local role when the register grid has focus. List the new shortcut in Settings → Keyboard shortcuts. Up and Down move through results while typing stays in the field. Enter opens the active item and Escape closes search.

### iPhone and Android phones

Reserve the **outermost trailing slot in the fixed top bar** for a single magnifier labelled **Search UrBudget**. It is top-right in left-to-right layouts and top-left in right-to-left layouts. Back stays at the leading edge. Keep the same slot when a large title collapses, on a pushed report or detail page, on pages reached via More and while scrolling. Provide a 44 × 44 pt iOS or 48 × 48 dp Android touch target. Keep the five tabs. Using the top bar also covers pushed pages without a visible tab bar.

```text
Browsing Transactions                 After one tap
┌─────────────────────────────┐       ┌─────────────────────────────┐
│ ‹ Transactions  Filters ⋯ ⌕ │       │ [⌕ Search UrBudget    |]  × │
│                             │       │ All  Transactions  Budget … │
│ 12 Dec   Maple Market       │       │ Results and related links   │
│ …                           │       │ …                           │
└─────────────────────────────┘       │ Keyboard                    │
                                      └─────────────────────────────┘
```

- **iPhone.** Add a toolbar to the More root and use the same slot on its pages. Open a full-height sheet with the field pinned below the safe area and Close visible. Dismiss the sheet before pushing a destination. Retain the query for Back. Keep the same entry on iOS 17 and newer.
- **Android.** Use the last visible slot after ⋯ on shared and standalone bars, including Welcome. Keeping Search at the edge prevents it from moving when overflow is absent and matches iOS. Match TalkBack order to the layout. Expand to a full-screen field at the top. Back hides the keyboard first, then closes search. Close dismisses both.
- **Android More.** The [drawer](../../android/app/src/main/java/app/urbudget/nativeapp/ui/App.kt) is a bottom sheet whose first item switches budgets. Add a fixed header inside the sheet above that card. Put the same icon at its trailing edge. It takes one tap within the sheet, at the sheet's top corner. Restore the drawer on cancellation.
- **iPad, tablets and folds.** Show the icon in the active browsing pane. Anchor a bounded panel clear of the hinge and Assistant. Support **⌘K** on iPad and **Ctrl+K** on Android keyboards. Keep one session per active window. Compact layouts use the phone presentation.
- **Compact Budget.** Keep a single bar with Views, month and arrows, ⋯ and Search. Move Assistant into ⋯ on compact phones. Move Help into Views when tight, including Android panes below 400 dp. Abbreviate the month visually while retaining its full accessible label. On other pages keep Back and Search, moving secondary actions into overflow first. Never hide Search or add a second toolbar row.
- **One-handed use.** A top corner can stretch thumb reach. Test with each hand on small and large phones. Record missed taps and grip changes separately from tap count.

### Local search and filters

The global magnifier starts a fresh search in All. Opening it from a result resumes the current search. Offer **Search all of UrBudget** from each local field, copying just its text and retaining the local state for Back.

| Local control | Behaviour |
| --- | --- |
| Transactions | Keep one sliders button labelled **Search and filter transactions** with the active filter indicator and tour target. On Android replace the local magnifier and keep the expanding filter bar. On iPhone replace the current **Filters and actions** menu trigger with an inline expandable bar. One tap exposes the local field, dates, flags and saved views. Retain remaining actions in a menu on that bar. Keep the global launcher visible. |
| Budget and Payees | Keep **Find a category** under Views on iPhone and inline on iPad. Category and payee fields filter their own pages. Preserve per-page results, selection and scroll. |
| Learn and Help | Keep **Search the glossary** local. Help retains contextual guidance and the current tour. Offer **Search Learn** with that page's cards and tour first at zero query. |

### Reach and exceptions

| Current state | How to reach the field | What remains in place |
| --- | --- | --- |
| Budget, Transactions, Accounts, Reports, Learn, Settings, More, Assistant or a pushed detail | One tap, click or shortcut. A read-only sheet or full-screen viewer that covers the normal control supplies the same launcher in its own top bar. | Tab, pane, scroll anchor, filters, report period, selected point and unsent text |
| Active local filter, scrolled list or collapsed sidebar | One action, even with the keyboard up | The local query and filtered list |
| Welcome, empty library or no open budget | One action in the fixed top row. Offer setup, accessible tools and built-in guidance only. | No open file or account required |
| Result opened from search | Back or the shortcut returns to the same results. A second shortcut in search focuses the current field. | Query, scope, focus and position until dismissal |
| Multi-select, an exclusive editor, the setup walkthrough, an active tour or a blocking confirmation | Finish or cancel the mode first, then one action. A draft must never be discarded by a shortcut. | Selection and editor guards own the current interaction |
| Startup loading, system picker, permission prompt, lock screen or app switcher | Wait for an interactive screen or return to the unlocked app. | No launcher during loading or outside the app |

### From opening to return

1. **Open.** Focus the field. Before typing, show available destinations such as Add transaction, Scheduled, Weekly check-in and Learn. With no budget, show only setup and accessible guidance. Show a contextual suggestion such as **How this category adds up** when applicable. Keep personal history out of this view.
2. **Type.** Start in **All** unless the person chose a scope, as in Help. Show one best match and up to three more results per relevant group. A direct answer occupies the best-match slot. Narrow to **Transactions** for receipts, payees and saved views, **Budget** for categories, accounts, bills, loans and holdings, **Go to** for reports, settings and actions, or **Learn** for guidance. A group can expand in place. **See all matching transactions** opens a temporary register view with the same scope.
3. **Inspect.** Make every row a single target with a type, title and short distinguishing detail. Offer a separate **Related** control beside eligible rows. It expands a list of links underneath, reachable by keyboard and touch. Keep the focused result stable as slower groups arrive.
4. **Return.** Back from a result restores the query, selected group, scroll position and focus. Closing search restores the original screen, month, report selection and filters. Normal navigation elsewhere ends the search session. Respect unsaved-change guards, including inline desktop edits. Cancel leaves the draft untouched.
5. **Recover.** Distinguish loading, no matches and a temporarily unavailable source. Offer to remove a filter, search all groups or retry the affected source. If a selected record disappeared, refresh results in place. Never silently open an unfiltered account or the first similar name.

**Protect the original task.** Capture the origin once. A trip from a report into a register, then search, then a lesson unwinds from lesson to results to register to report. Preserve the report's own Back action. Refresh against the current revision on return. Opening search from a sheet must use its active presenter so the field never appears behind a modal.

## 4. How matching works

**Start with ordinary words.** Match names, paths, short descriptions, glossary definitions, lesson titles, summaries and card text. Use curated phrases for requests like “where did my money go” and “how do I…”. Link one matching lesson once, with a short excerpt explaining the match. Opening a lesson starts its normal player. A preview never records progress or gives away a quiz answer.

**Offer filters as visible choices.** Typing `Maple last month` offers a payee and date range. Typing `Groceries Checking` offers category and account chips. Support text, payee, memo, account, category with subcategory selector, receipt and split amount, status, flag, approval, missing category, date range, split, inflow, outflow and transfer. Accept existing desktop prefixes such as `payee:`, `category:` and `is:` as optional shortcuts. Every filter can also be picked without knowing the syntax.

- Keep literal matches available when a name resembles a command, amount or date. Show competing interpretations separately. Require a choice for ambiguous names, using group, account or parent paths. Unknown filters remain editable text. Only a recognized prefix starts a field. Quoted text is literal, so punctuation in names is safe.
- Match every free-text word, in any order. Combine different filters with AND, alternatives in the same name field with OR, and amount bounds as an intersection. Show the interpreted bounds. Parse amounts in the budget's format and compare integer hundredths by magnitude on the visible account side. A **receipt amount** filter applies to the whole receipt on that side. A category's **spending** uses its contributing lines.
- **Payee contains** uses folded discovery text. **Payee is** uses the exact stored spelling and punctuation, matching the report's payee key. List similarly named variants separately. Keep `workflows::normalize_payee` for current suggestions and rules. Text can match either a receipt or split payee. For spending, a split's own payee wins. Label receipt history and spending contributions separately when their scopes differ.
- Offer **Receipt amount** and **Split amount**. 54.20 finds the grocery line under Split amount. A receipt amount of 72.40 plus Groceries finds the purchase. A split amount of 18.20 plus Groceries finds nothing. Apply direction on the chosen side. Use strict `>` and `<` in global search and in new desktop register expressions. Desktop currently converts them to inclusive bounds. Update its parser, labels, tests and release notes. Phone register fields **At least** and **At most**, `>=`, `<=`, `≥`, `≤` and Between stay inclusive. Preserve a strict chip passed to a phone register without translating it into an inclusive field.
- Search all entered history by default. Use the viewed month for category summaries. Relative dates follow the local day. Keep the [saved-view preset](../../desktop/src/savedViews.ts) and resolved dates together so “last month” advances on reopening. Fixed ranges stay fixed. Align “due next 7 days” with [the widget window](../../crates/urbudget-core/src/widgets.rs), including today through today + 7. Show both endpoints, put arrears in a separate group and distinguish upcoming bills from the subset with known shortfalls.
- Rank an explicit scope or intent first, then exact titles and names, word prefixes, other text and finally typo suggestions. Favour Learn for “how do I”, destinations for “open”, and transactions for explicit amount filters. For a payee prefix in All, prefer the payee over its individual purchases and the shorter matching name over a longer one. Break remaining ties by relevance to the current page, then transaction date descending where applicable, then stable key. Keep exact results from other groups visible. Restrict typo suggestions to longer names and titles. Never silently correct amounts or identifiers.
- Follow [UrBudget's localization guide](../LOCALIZATION.md) for all 14 languages. Use a versioned offline catalog of intent keys, aliases and subject/period slots per language. Test at least one positive and one ambiguous phrase per supported intent and locale. Recognize unspaced CJK subjects and periods, Arabic vowel marks, tatweel, the definite article and variants of alef, ة/ه and ى/ي, German ß/ss, Turkish dotted and dotless i, and full-width input. Use article removal only for fallback suggestions. Preserve words such as `ألوان` and `ألف`. Never merge identities based on weaker variants. Include the Rust normalization dependency in the core manifest and update the workspace lockfile for locked builds. Wait for composition to finish before Enter opens anything.
- Use the budget's currency and separators. Accept Arabic-Indic digits, `٫`, `٬` and Unicode minus. In a dot-grouped VND budget `25.000` is 25,000 whole units stored as 2,500,000 hundredths. Show the interpretation before applying a filter if ambiguous.

**Examples of ranking and ambiguity**

| Input | First result | Also show |
| --- | --- | --- |
| `Available` | An exact category with that name, if present | Glossary definition and the lesson on category numbers |
| `what does available mean` | Definition with a link to the lesson | The selected category's explanation, if available |
| `open reports` | Reports | Learn's Reports lesson |
| `Maple last month` on 17 December | Offer November 1–30 as a chip | The literal phrase. Applying the chip returns Maple Market Express in the sample. |
| `Mapel` | Suggest Maple if it is a strong name match | Keep the original query until the person chooses the correction |
| `03/04` | Literal text plus a labelled date choice using the budget's format | A date picker for clarification. Never silently assume a year or swap day and month. |

Only recognized phrases produce a structured answer. For an unsupported question, offer matching records, filters and Learn content. Do not infer a financial conclusion from keyword overlap.

### Keep the numbers trustworthy

1. **Period.** Pass [CalculationContext](../../crates/urbudget-core/src/calendar.rs) to [explanations](../../crates/urbudget-core/src/guide/explain.rs) and [check-in](../../crates/urbudget-core/src/guide/journey.rs). Both currently call `engine::calculate`, which can read the device month indirectly. Switch both to [calculate_in](../../crates/urbudget-core/src/engine.rs) with the same as-of day as funding, loans and occurrences. Check-in uses today's month. Explanations retain the selected month. Refresh at local midnight and on resume.
2. **Exact dates.** [Reports](../../crates/urbudget-core/src/reports.rs) accept whole months. Use Spending for full-month scopes it can reproduce. For day ranges, run [the Spending visitor](../../crates/urbudget-core/src/spending.rs) over the enclosing months, apply inclusive day bounds and remaining filters to each contribution before summing, then open those lines in Transactions. For month-only Net worth offer a month choice.
3. **Receipts.** Match split payee, memo, category and amount on one line, allowing shared receipt fields. Sending legs have individual memos and share the receipt's status and flag. On the receiving side, use each leg's own memo, flag and clearing status. **Savings · Reserve** matches the 30 leg within a movement of 50. **Savings · blue · uncleared** matches nothing. Internal transfers add no spending. Update the guide's card-payment calculation to include split transfers using the engine's payment rules, excluding card-to-card debt moves.
4. **Categories.** Use [the resolver](../../crates/urbudget-core/src/subcategories.rs) for All, No subcategory and a specific child. An unresolved reference counts in its parent's plain bucket and displays Subcategory unavailable. A missing child in a saved filter prompts repair. Distinguish duplicates by path and stable ordinal. Hidden categories and archived children remain searchable for history. Children show **Available in {Parent}** and have no separate target.
5. **Accounts and targets.** Use [accounts::view](../../crates/urbudget-core/src/accounts.rs) and its eligibility checks for Cash, Credit, Tracking and Closed. Group a card with its payment category. Respect `card_destination`, `payment_source`, `purchase_account` and `loan_capable`. Choose an eligible on-budget account for expenses. Offer Reopen on closed accounts. Use `CategorySummary.effective_target` and its optional `removable_surplus` for linked loan goals, even if the stored target is zero. Use the stored target for ordinary goals. Route incomplete, Membership and Unavailable cases to review.
6. **Bills.** Index [schedule templates](../../crates/urbudget-core/src/schedules.rs) including paused ones. Use [occurrences](../../crates/urbudget-core/src/occurrences.rs) for active dates and keep original and projected dates separate. For “Did I pay rent?” show **Linked entry** only for the exact scheduled transaction ID `scheduled:{id}:{date}`. Otherwise say **No linked entry found** and offer the payee history. A similar amount or a clearing mark cannot prove payment. Show arrears grouped by schedule with count, total and date span. Expand `Arrears.missed` for each date and remaining amount.
7. **Short bills.** Use [funding::reservations](../../crates/urbudget-core/src/funding.rs) or `reserve` with the existing occurrence read. Retain Funded, Short and Unknown and the evidence. Match [widget warnings](../../crates/urbudget-core/src/widgets.rs) before display limits, including eligible arrears, the inclusive horizon and `short > optional`. Exclude optional-only shortfalls. Show the warning window and distinguish arrears from upcoming bills. An unknown status proves neither funding nor a shortfall.
8. **Loans.** [loanSummary](../../crates/urbudget-core/src/loan_reads.rs) gives the balance, first open installment, estimate and reviews. For a saved plan, read [loan_timeline::for_loan](../../crates/urbudget-core/src/loan_timeline.rs) for actual installments. Show required remaining amounts due this month, earlier required arrears and optional extras separately. Respect partial and unmarked payments allocated oldest first. Only required balances past their due date are overdue. Set the missing loan ID on paired schedule arrears in `occurrences.rs` and preserve the original installment key so a schedule and its loan count once. Test a group containing paired and unpaired dates.
9. **Loans without plans.** Show current balance, any supported terms-based estimate and **Set up a plan**. State that the monthly requirement is unavailable. Separately list actual scheduled bills. Use [loanSchedule and loanCompare](../../crates/urbudget-core/src/loan_views.rs) for projections and comparisons. Reserve Paid off for confirmed payoff. Resolve [holdings](../../crates/urbudget-core/src/investments.rs) by account and instrument with valuation date.
10. **Attribution.** Explain today's [payee choice](../../crates/urbudget-core/src/payee_choice.rs) alongside the saved category. A [reimbursement](../../crates/urbudget-core/src/reimburse.rs) links to an expense transaction. Show the credited lines without inventing an original split pairing. With no valid link show the credit alone.

### One count for Needs a category

Use [ledger::needs_category](../../crates/urbudget-core/src/ledger.rs) on each recorded split through the local as-of day. Count each saved transaction once and keep the matching lines and budget-side account. This handles transfers in either direction, moved placeholder categories, starting balances and deliberate Unassigned choices. A missing subcategory alone never qualifies. Exclude future entries and templates from this count. Future records remain searchable by name or date.

Add a shared read returning transaction IDs and line references. Use it in Search, the weekly check-in, the [first-month guide](../../crates/urbudget-core/src/guide.rs), Budget, sidebar, widgets and the default register filter. Replace the guide's current predicate and derive the drill-down from the same set. Explicit historical report ranges retain their selected dates. See the [seven measured cases](2026-12-17-search-review/README.md#category-count-probe).

For **What needs attention?**, keep each group's membership and open that exact list. Include loan repairs, funding reviews, incomplete forecasts and local review notices. Groups may overlap. Never add overlapping counts into a single total or report an all-clear from partial data.

## 5. Implementation

The changes below are proposed work. The linked files show the existing integration points.

### Shared Rust logic

Build a read-only `search` module in [urbudget-core](../../crates/urbudget-core/src/). Put normalization, intent recognition, filtering, ranking, result limits and typed destinations here so all clients agree. Allow each source to respond independently.

- **App and Learn.** Define a shared `DestinationKey` registry for section 2. Give each key a stable ID, supported platforms, required capabilities, arguments and localized aliases. Clients report available handlers, visible titles and breadcrumbs. Map “Move funds” and “Move money” to one key. Use the [platform-specific Learn catalog](../../crates/urbudget-core/src/guide/content.rs) keyed by kind and ID. Rebuild on language or capability changes. These sources work without a budget.
- **Saved views.** Read names and IDs from the [desktop](../../desktop/src/savedViews.ts), [iOS](../../ios/UrBudget/Core/SavedViews.swift) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/SavedViews.kt) stores for the active profile and budget. Reload by ID on selection. Invalidate on rename, deletion, restoration or profile change. Keep saved predicates out of the public catalog.
- **Open budget.** Build a compact in-memory index of allowed display fields and record references on a worker. Share repeated names. Cache calculations and occurrences separately by context so a new day or month does not require reindexing every receipt. Request costly breakdowns only for a question or selection.
- **Review notices.** Services supply sync and import summaries. Clients supply local saved-view problems and Android's pending Bank messages count. Derive holdings and loan reviews from the open budget when possible. Pass only typed summaries into Rust. Search must work when a source is offline.

### One query from input to destination

Turn words, selected chips and related links into the same typed query. Resolve the subject and period once, then use that query for matching, the answer and the destination. For example, both ways of asking for December grocery spending in section 2 resolve to the same spending query for category `food` and month `2026-12`. The spending calculation supplies both the total and contributing lines. Open the scoped report when it can reproduce the answer, otherwise open the matching lines in Transactions.

| Object | Data and responsibilities |
| --- | --- |
| `SearchContext` | Scene or window, local profile, active budget identity, committed revision and draft generation, access, platform, capabilities, captured language, attention revision, formatting, privacy and `CalculationContext` (viewed month, as-of month and as-of date) |
| `ClientAttentionState` | Profile and budget identity, source revision, as-of time and a list of groups. Each carries kind, availability (complete, partial, unavailable or unsupported), count if known, destination key and an opaque local handle to the exact members. No raw messages or conflict contents. |
| `SearchRequest` | Session, increasing request number, text or selected link, scope, explicit filters, page size and optional cursor |
| `ResolvedQuery` | Intent, exact subject IDs or unresolved choices, account side, line selector, date rule and resolved inclusive bounds, filters, and remaining literal terms |
| `SearchPage` | Matching session and request number, resolved query, best match, grouped rows, counts when known, source state and next cursor |
| `SearchHit` | Stable key including result kind, match reason, display fields, optional answer with supporting references, primary destination and related destinations. Format amounts only in the client. |
| `SearchDestination` | A registered `DestinationKey` with typed arguments such as account ID, setting anchor, report and period, contribution scope or Learn kind and ID. Never use a label, raw text or list position as a route. |

For a recognized question, use the same Rust read that populates the destination. Return an answer only when the subject is resolved and the source is complete. Otherwise show the disambiguation choices, verified partial evidence or unavailable state. A click on an answer and a click on the equivalent related link use one route handler. A client must never construct the answer by inspecting visible rows. Revalidate local group handles before opening. Refresh in place if membership changed. Unsupported groups are absent. Mark unavailable and partial groups explicitly.

**Snapshot and query lifecycle**

1. **Prepare once.** Add a session service in [urbudget-services](../../crates/urbudget-services/src/). At initial load or a full replacement, capture the current draft using [Store](../../crates/urbudget-core/src/store.rs). Serialize desktop preparation with writes through the [bridge](../../desktop/src/bridge.ts) using `Store::snapshot_draft(patch)`. On mobile follow the private [runtime](../../crates/urbudget-services/src/runtime.rs) read path using `Store::working_copy(expectedToken)`. Both copy the budget. Release the store lock before indexing and publish only if the context still matches.
2. **Read independently.** Desktop's existing `read()` shares the save queue. Give `search_query` its own Tauri invocation against the immutable prepared index. Register the mobile read in the independent branch of `Runtime::dispatch` so it bypasses the command lock. Neither path copies the ledger per keystroke. Show app and Learn matches immediately. Coalesce expensive requests, cancel superseded work and bind every cursor and response to the session, context and request number.
3. **Refresh selectively.** Use [changed records](../../crates/urbudget-core/src/patch.rs) to update the affected entries, related names and cached answers after edits, undo, imports and sync. On a revision gap rebuild once. Revalidate access, identity, capabilities and record ID at selection. Discard stale line keys and rerun the query after a split changes.
4. **Keep language consistent.** Thread the request language through Learn, guide and answer reads via [tr_in and format_in](../../crates/urbudget-core/src/i18n/mod.rs). Do not switch the process language to translate a query. On a language change, invalidate the catalog and issue a new request number, rejecting prior replies even after switching back.
5. **Use one matcher.** Global search, ordinary register filters, saved views and **See all** use the same Rust `ResolvedQuery` for transaction membership and matched lines. Keep the register's account scope, order, local UI and shortcuts. Client indexes can render and sort rows. Filter and count before paging. Pass an immutable query or scoped result handle to the register so clients never reparse text, copy large ID lists or mistake page one for all matches.

### A safe handoff to Transactions

- **Focus and selection are different.** Open one row with a scroll anchor and temporary highlight. Expand the relevant lines. Do not set bulk selection, start an editor, mark a payment approved or change the current view. Desktop's existing `focus` selects rows, so add a separate inspection path.
- **Distinguish missing, loading, empty and stale filters.** Only an explicit unrestricted state shows the whole register. A query with no hits shows an empty view. After inline edits retain the scroll anchor and unaffected rows, withhold stale amounts and suspend bulk actions and export until refreshed. Publish the replacement atomically. Clear old content immediately if access changes.
- **Preserve transfer rows.** Search shows one receipt per account with matched leg details and the account net. On desktop keep the register's existing per-leg rows and focus the matching row. For both Savings legs show **1 transaction · 2 receiving rows**. On phones expand the movement and highlight the matched leg. A 30 match must never select or clear the 20 leg. Preserve per-leg reconciliation, bank matching and running balances.
- **Separate receipt identity from spending identity.** A match carries saved ID, visible account, matched line keys and revision. For spending use [spending::visit](../../crates/urbudget-core/src/spending.rs) and `Line::line_key()`. For other records retain the source transaction and per-side leg references. Count one receipt even if several lines qualify. Never persist split positions across edits. Use ordinary register predicates for transfers and income that the Spending visitor excludes.
- **Make export scope explicit.** Search itself offers no export action. When a temporary query reaches the register, wire its scope into the existing filtered-state checks on every client. Describe standard register CSV as whole receipts, including other splits. For a request for matching lines, only offer a supported scoped export based on the actual contributions. If exact scope is unavailable, say so. Zero matches must never export the budget. Require a fresh result and the normal privacy checks.
- **Save reusable filters.** Save through the register only. Refuse a transient list of IDs or a non-reusable answer and explain why. Preserve exact and contains, receipt and line amounts, strict and inclusive bounds, status, direction, child selector, preset or fixed dates and ordering.

### Saved views and downgrade safety

Keep the device-local F07 **list version at 1** and version each view separately. This change never affects the budget file format.

1. Read valid schema 1 desktop terms and phone fields without rewriting on open or prompting for repair. Convert them into the shared query in memory. Preserve the original inclusive operators, date presets, fixed dates and ordering. Apply the shared word and accent matching to unquoted free text in existing views too. Preserve explicit phrases, exact payees and structured filters. Explain that text matches may change and offer quotes for a literal phrase.
2. Write **view schema 2** for new or explicitly updated views. Keep the same stable ID when editing. Retain the top-level `account` string on every view, using `""` for all accounts or the account ID for one, as required by [the desktop menu](../../desktop/src/SavedViewsButton.tsx). Put the typed filter in `query` and omit `predicates`. This lets the old iOS decoder retain the unreadable object instead of re-encoding only the fields it recognizes. Preserve unaffected views byte-for-byte where possible and always preserve unknown fields.
3. Keep unknown schemas listed with upgrade guidance. Disable repair and open-anyway for unknown formats. Offer repair for broken references in understood formats. Never run them as unrestricted queries. Verify downgrade, editing a different view and re-upgrade on all three clients. An old build must still list its valid views and retain the untouched newer record. Never overwrite a newer list version.

### Client integration

| Client | Entry points and work |
| --- | --- |
| Desktop | Refactor the early returns in [App.tsx](../../desktop/src/App.tsx) into a common dialog and shortcut host with separate first-run, empty-library and app branches. Exclude loading and SetupWalkthrough. In [Sidebar.tsx](../../desktop/src/Sidebar.tsx) place both launchers between the top controls and `.sidebar-scroll` in [shell.css](../../desktop/src/shell.css). Only the current variant renders. Register [Tauri commands](../../desktop/src-tauri/src/lib.rs). Adapt [RegisterFilter](../../desktop/src/Register.tsx), [search controls](../../desktop/src/search.ts) and [Learn routing](../../desktop/src/guideState.ts). Keep the mounted report's Back handler. |
| iOS | Own search in the scene's [RootView](../../ios/UrBudget/App/UrBudgetApp.swift) above `WelcomeView` and `MainTabs`. Add a [More root toolbar](../../ios/UrBudget/Screens/More/MoreView.swift) and supply one launcher to each active stack or viewer. Restructure the Budget toolbar and [transaction filters](../../ios/UrBudget/Screens/Transactions/TransactionsList.swift). Keep routing scene-local. Extend [RegisterTarget](../../ios/UrBudget/Screens/Budget/BudgetView.swift) and [RegisterIndex](../../ios/UrBudget/Core/RegisterIndex.swift) for exact focus and scope, separate from Assistant's `only`. Use [GuideLearnView](../../ios/UrBudget/Screens/Budget/GuideLearn.swift) for lesson requests. |
| Android | Host search in [UrBudgetApp](../../android/app/src/main/java/app/urbudget/nativeapp/ui/App.kt) above Welcome and the keyed `BudgetContent`. Clear private state before identity changes. Reserve the final action in common and standalone bars and add a fixed header to MoreDrawer. Use `openPage`, `openRegister` and `guide.openLearn`. Extend [RegisterTarget](../../android/app/src/main/java/app/urbudget/nativeapp/ui/BudgetScreen.kt), [RegisterIndex](../../android/app/src/main/java/app/urbudget/nativeapp/RegisterIndex.kt) and [TransactionsScreen](../../android/app/src/main/java/app/urbudget/nativeapp/ui/TransactionsScreen.kt) with a non-restorable query scope. |

**Route checks.** Test every key against every client's handler list. An unsupported feature needs an explicit capability exclusion. A missing handler fails the build. Add scroll anchors to phone Settings and open Android Assistant settings within Assistant. Extend the desktop [Scheduled list](../../desktop/src/SchedulesModal.tsx) with a `scheduleId` and optional original due date. Scroll to the template or missed date without selecting a different schedule. Resolve loan details by account ID. Ask for an account if missing. Preserve all navigation and form guards.

**Integration baseline.** Use the integrated December candidate for [storage, access and patches](../archive/2026-12-17-implementation/01-storage-sync-and-protection.md), [accounts](../archive/2026-12-17-implementation/02-accounts.md), [entry and reconciliation](../archive/2026-12-17-implementation/03-transaction-entry.md), [payees and reimbursements](../archive/2026-12-17-implementation/03b-rules-and-reimbursements.md), [imports](../archive/2026-12-17-implementation/04-imports.md), [occurrences](../archive/2026-12-17-implementation/05-occurrences-and-posting.md), [payoff](../archive/2026-12-17-implementation/06-payoff-experience.md), [funding](../archive/2026-12-17-implementation/07-funding-and-forecast.md), [reports and views](../archive/2026-12-17-implementation/08-reports-and-views.md), [widgets and reminders](../archive/2026-12-17-implementation/09-widgets-and-reminders.md) and [privacy](../archive/2026-12-17-implementation/10-privacy.md). Confirm each actual route against the build used for search.

## 6. Privacy and accessibility

- **Scope.** Index only the active budget, including practice. Read [Listing.update_required](../../crates/urbudget-core/src/budgets.rs) from `list_budgets` and recheck active [Store access](../../crates/urbudget-core/src/store.rs) without opening files. For `update_required`, withhold all private rows, calculations and writes. Offer help and update options. With no open budget, offer available setup and guidance. Searching never opens a writable store or upgrades a file. Actions use the existing edit review.
- **Fields.** Allowlist visible fields by name in Rust, including `extra["importedPayee"]` only on clients that display it. Add a typed read of `Budget.extra["moneyMoves"]` for month, category changes and amounts. Match [movement history](../../desktop/src/moves.ts) and label unitemized adjustments separately. Never traverse arbitrary `extra` JSON. Exclude `source`, `sourceExport`, `bankImportIds`, raw bank and SMS payloads, assistant chats, backups, attachments, credentials and sync secrets.
- **Local operation.** No network, assistant call, system indexing, disk history, analytics with text or IDs, sync or write during search. Keep bridge arguments and raw queries out of logs, errors and toasts. An explicit **Open Assistant** link can open the normal composer. Do not copy the query, send it or include financial context automatically.
- **Hide amounts.** Apply the device policy before first paint and on Back. Keep matching amounts. The person's active input and bounds, such as `>100 <200`, remain readable and editable. Mask ledger-derived values, restored amount chips and generated prose in the visual and accessible UI, hover, copy and snapshots. A reveal applies to one field or answer and resets on close, background, desktop focus loss or budget switch.
- **Personal text.** When amounts are visible, show the matching excerpt. When hidden, use **Matched memo** for receipt, split and transfer-leg previews. Warn that personal text such as names or typed amounts can contain figures. **See all** retains the register's usual display of personal memos. Preserve stored text.
- **App switching.** On phones cover search before deactivation and app-switcher capture, regardless of masking. Keep state in memory for up to 60 seconds in the background. On resume check elapsed time, validate identity and refresh before removing the cover. Expire the session on timeout. Rotation and folding alone do not end it. On desktop blur, remask temporary reveals. Add a neutral search cover only when Hide amounts is on, so a visible receipt can still be compared in another window when it is off.
- **Lifetime.** Never restore private text or IDs from saved-state bundles, SwiftUI scene restoration or browser storage. Clear state and release the index on lock, access loss, profile switch, budget close or replacement. Evict the index under memory pressure.
- **Keyboard.** Use a labelled combobox and grouped grid inside the desktop dialog. Up and Down update the active descendant while DOM focus stays in the input. Keep text editing and composition intact. Give the primary target and Related separate cells. Tab and Shift+Tab cycle between the input, scope tabs, removable filter chips, the active row’s Related action when present and Close. Skip absent controls and keep focus in the dialog. Escape restores the invoker. Test typing immediately after moving through results.
- **Accessibility.** Test VoiceOver, TalkBack and desktop screen readers. Announce headings and settled counts, support large type and RTL, pair every icon or colour with a label and let long category paths wrap.

## 7. One implementation and release

### Implementation brief

**Owner** — The search integration lead owns the shared contract, application shells, changes to existing registers and the release decision. The file map is in [section 5](#5-implementation). At implementation kickoff, follow [Requests](../../CLAUDE.md) to find or create the search Request, record its ID and create the S01–S15 tracker rows with owner, status and evidence. Keep private requester details out of the repository.

**One build sequence** — Begin with regression tests for the internal split transfer miscount in guide and check-in, and the omitted split payment in card help. Fix both at their shared sources if still present on the December baseline. Then integrate the matcher, schema 2 reader and writer, attention sets and reconciliation-safe handoff in the existing registers. Run S01–S05 against all clients before wiring the global interface to those reads. Then integrate the launchers, answers, destinations and local notices. Rerun S01–S15 on the same candidate. Neither step ships separately.

**Text inventory** — Engineering supplies English drafts, result examples, UI and accessibility keys, alias tables, intent slots and ambiguity tests. Use the [localization workflow](2026-12-17-implementation/gemini-localization.md) for Gemini's final English review and 13 translations. Keep the phrase catalog testable separately from interface strings. Update Help and platform guides. Include these changes in the release notes.

- Transaction search and saved views match unquoted words in any order and ignore accents. Use quotes to search for an exact phrase.
- On desktop, new `>` and `<` filters exclude the boundary. Saved inclusive bounds remain inclusive.
- **Needs a category** now consistently excludes future-dated entries and internal transfers in the sidebar, Budget, default register filter, weekly check-in, first-month guide and widgets. Counts may change. Future entries remain searchable.

### Acceptance matrix

Use section 2 as the required journey list. Record input, intent, matching IDs or answer, destination, Back behaviour and capability for each client. Tie observations to check ID, build, fixture, device, locale and timing. A wrong answer, missing applicable route or unverified journey blocks release. Record platform exclusions explicitly.

| ID | Check | Pass condition |
| --- | --- | --- |
| S01 | Shared matcher | Automate the [ten register examples](2026-12-17-search-review/README.md#what-the-current-clients-actually-do) in Rust and each register. Recheck against global Search and See all. Verify split isolation, zero hits, pagination, deletions, whole-receipt export and strict versus inclusive bounds at 72.40. |
| S02 | Transfers | Search counts one receipt. Desktop retains two incoming Savings rows. Phones expand the movement. Reserve opens only the 30 leg. Verify independent clearing, reconciliation, running balances and bank matching. |
| S03 | Saved views | Open old and new views together. Verify no rewrite on read, fixed and advancing dates, shared word matching, preserved inclusive bounds, both top-level account forms, repair, strict filters and the [downgrade round trip](2026-12-17-search-review/README.md#saved-view-probe). |
| S04 | Attention | Run the [category cases](2026-12-17-search-review/README.md#category-count-probe). Compare IDs and counts across Search, check-in, first-month guide, widget, sidebar, Budget and register. Test the guide’s display threshold separately. Refresh a local notice while opening it. Missing evidence cannot produce an all-clear. |
| S05 | Register performance | Compare register-only typing against the December baseline per client using the same device, build mode and data. Require no regression in warm input-to-render p95. Include edits and a concurrent save. |
| S06 | Reach | One action focuses the field from each browsing state in section 3. Capture the compact Budget bar, iOS More root, Android More sheet, Welcome, a scrolled detail, collapsed sidebar and large-type RTL using the [UI reference checklist](2026-12-17-implementation/ui-references.md). Test both keyboards, thumb reach, editor guards and tours. |
| S07 | Same answer | Both paths to December Groceries show 64.20 spent on `small:0`, `mixed:0` and `credit:0`, with 135.80 available. A term and its lesson open separately. |
| S08 | Subcategories | Run [A4](2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s11-1) on a disposable [fixture](../../shared/fixtures/subcategories.json) prepared at schema 3 before search, as in the [A4 cross-check](2026-12-17-search-review/README.md#category-count-probe). Three receipts and four lines give Food 55, Groceries 40, Coffee 5, plain 10, available 445 and card reserve 45. Include duplicate, archived and invalid references. |
| S09 | Bills and loans | A one-day scope never widens. On 17 December include the 24th and exclude the 25th for the seven-day window. Test paused templates, exact posting links, grouped missed dates, unmarked partial payments, no-plan terms, paired arrears, optional-only shortfalls, split card payments and unknown funding. |
| S10 | Ambiguity and evidence | Resolve Plan, shared payee/category/lesson names, duplicated child paths, two cards and duplicate holdings. Verify linked and unlinked credits, changed payee defaults and missing historical evidence. |
| S11 | Destinations | Verify the handler matrix and exact focus for settings, schedule and date, reports, loan and holding, Learn items, forms and contextual Help. Previews never save, advance progress, send data or start practice. |
| S12 | Navigation and freshness | From a filtered report drill-down open search twice, visit a lesson, then return. Preserve filters, month, scroll, draft and original Back path. Cross midnight, edit, undo, sync, rename and switch budgets with identical IDs during a slow query. Reject stale replies. |
| S13 | Language and access | Exercise all 14 locales, mixed scripts, `بقالة`, `ألوان`, `٧٢٫٤٠`, `７２．４０`, Turkish names, ß, VND, Japanese composition, long translations and two rapid language switches. Test arrows then typing, both Tab directions through scopes, chips, Related and Close, focus restoration and screen readers. |
| S14 | Privacy | Test offline, practice, empty library and update-required files. Toggle hiding mid-query. Check typed bounds, memo previews, register handoff, speech, logs, cover, short and expired background returns and single-field remasking. No budget write or upgrade. |
| S15 | Search performance | Measure cold and warm results, cancellation, refresh after an edit, concurrent saves and peak memory with both register and search open. No per-keystroke ledger clone. |

**Benchmark.** The [existing L11 benchmark](../../desktop/src-tauri/tests/performance.rs) already uses 50,000 transactions with loans. It measures engine operations. Extend its generator into a shared, deterministic search workload for the QA tools. Include varied and unique names, long memos, mixed scripts, incoming transfers and split-heavy receipts. Run identical keystrokes on the baseline and candidate. Keep the [earlier host measurements](2026-12-17-search-review/README.md#performance-observations-and-limits) separate from device timings.

**Proposed targets.** Measure input to rendered result including debounce. Aim for p95 under 100 ms for app and Learn, under 200 ms for warm budget results and a first cold budget result within one second. Coalesce expensive reads while returning cheap matches immediately. Avoid a second full ledger in memory.

Run the [repository checks](2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#verification) for Rust, desktop, iOS, Android and translations. Include iPhone, iPad, Android phone, tablet or foldable, macOS, Windows and Linux.

### Coordinated publication

1. Build from one verified commit using [each platform's versions, tags and workflows](../../RELEASING.md). Validate the desktop draft, TestFlight and Play internal builds together. After a fix, rebuild the candidate and rerun affected checks across clients.
2. Hold the approved mobile builds for manual release on iOS and managed publication on Play. Make one go/no-go decision after all checks pass. If any client is blocked, hold the others.
3. In one release window, initiate the two mobile releases, then publish the desktop draft. That makes desktop downloads public and triggers [Microsoft Store submission](../../.github/workflows/store.yml). Verify each channel and track certification separately. Store processing can delay availability.
