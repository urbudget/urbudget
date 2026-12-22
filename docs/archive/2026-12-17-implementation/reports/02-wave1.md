# Brief 02 · Accounts and payment sources · wave 1 report

## 1. Branch and commits

Branch `worktree-agent-a6bbaa63f059725b8`, worktree `.claude/worktrees/agent-a6bbaa63f059725b8`, based on `claude/release-2026-12-integration` at `c133b5f9`. Not pushed.

| Commit | What | Requests |
| --- | --- | --- |
| `8521cb1f` | Rust: `accounts.rs` predicates, view, opening-balance modes, create/update, card payment, moves, B05 default, Fresh Start type hook; commands; Tauri commands; shared fixture | 37–41, 46 |
| `da06b13f` | Desktop: four sidebar sections, form balance modes, setup modes, eligible card payments, B05 defaults, report groups, loan rule | 37–41, 46 |
| `864a3098` | Android: same rules, account form and card payment through the engine, B05 default | 37–41, 46 |
| `945fbfc2` | iOS: same rules, account form and card payment through the engine, loan rule in the register, B05 default | 37–41, 46 |
| `70f47e55` | Desktop and Android Budget page: Make a payment on a payment category only for an eligible card | 38 |
| (this report's commit) | Text inventory `inventory/02.md` and this report | — |

## 2. Delivered, by platform

**Rust (`crates/urbudget-core/src/accounts.rs`, new)** — one source of truth for every client:
- Type, kind, archive, budget membership, net worth, section (Closed, then Cash, Credit, Tracking by kind), purchase eligibility, payment source (open budget cash), card destination (open budget credit with its payment category), loan capability (saved terms, or a tracking account of a loan type; a balance alone never is), balances and the four section totals under the net-worth policy (`view`).
- C02: `BalanceMode` `owed` / `positive` / `signed`, checked arithmetic (`signed_opening`). `setup.rs` `AccountAnswer.balanceMode` is optional; absent keeps the legacy rule (setup negates a card). `accountCreate` applies the same rule; an absent mode is signed. Edits (`accountUpdate.openingBalance`) are signed and kept verbatim; nothing rewrites existing balances.
- X20: `preserve_imported_types` writes a recognised imported type (`source.type`, accounts.ts mapping) before Fresh Start drops the source; no type evidence leaves the account alone. Called from `fresh_start::prepare` (one line).
- C03: `cardPayment` (apply) and `cardPaymentPreview` (read). Checks the card and the source before any change, builds one uncleared transfer with no category line (no income, uses the payment category's reserve), dated-ahead payments go to Scheduled via `through`, retries with the same id are idempotent, an optional `revision` refuses a stale preview with `CONFLICT:`.
- C04: `move_within_section` changes only the moved section's slots in the flat order, refuses another section, an unknown id, a no-op and (with `expected`) a section whose shown order is stale.
- C05: `accountCreate` (account plus its payment category, one change) and `accountUpdate` (rename renames the payment category found by `paymentAccountId` only when the name changes; `creditLimit: null` removes the limit; unknown keys and budget membership kept; type changes stay within the kind; close/reopen; creates a missing payment category for an on-budget card). `accountUpdatePreview` returns the `Impact`.
- C06: loan capability rechecked on a type change (`Impact.loanCapableBefore/After`).
- B05: `purchase_account` — existing, draft, scope, previous, then the first open budget account Cash then Credit, never tracking, closed or off-budget silently.

**Desktop** — sidebar shows Cash, Credit, Tracking, Closed with distinct headings; old collapsed `budget` key migrates once to Cash + Credit (`lb:sidebar:sections:v2:<id>`); sidebar moves and keyboard steps stay in section and refuse stale drags; close/reopen and Undo through `accountUpdate`. Account form: new liabilities take the size with Money owed (default) / Positive balance and a signed preview, pasted minus means owed; create and edit through `accountCreate` / `accountUpdate` with loan details in the same transform; edits send only changed fields, an untouched type keeps the stored type. Setup walkthrough: per-card mode and `balanceMode` in the answers. Card payment: only eligible sources, empty state with Add account, no coercion, paid through `cardPayment`. Make a payment only for eligible cards (Register, Budget inspector). Reports' account filter: separate budget / tracking / closed groups by membership (off-budget non-tracking accounts sit with Tracking), Overview spendable = purchase-eligible, transfer card flag needs both sides in the budget, Activity uses the shared `onBudget`. Planner loan entry uses `loanCapable`. B05 in `TransactionForm`, all-accounts register new row, schedule dialog, guide import, keep-up and bank import.

**Android** — `AccountTypes` predicates and helpers; Accounts moves in section with stale-order refusal; close/reopen and Undo via `accountUpdate`; account dialog with Money owed / Positive balance and preview, create and edit through `accountCreate` / `accountUpdate` (`vm.saveAccountChange`, loan edit and command in one change); card payment sheet limited to eligible sources with a Notice and Add account action, paid through `cardPayment`; Make payment only for eligible cards (register, Budget category sheet); B05 default in `TransactionsScreen`. Loan entry was already `AccountTypes.hasLoan` (loan types only).

**iOS** — `AccountTypes` predicates and helpers; Accounts loan rule now `LoanMath.hasLoan` (was any tracking liability), Make a payment only for eligible cards (Accounts menu, register, category sheet), close/reopen via `accountUpdate`, moves within section from the shown order; account form with segmented Money owed / Positive balance, preview, pasted-minus handling, create/edit via `accountCreate` / `accountUpdate` (`store.committing`, edit verifies the original record); card payment sheet sources via `paymentSources`, Notice with Add account, paid through `cardPayment`; register loan check (`TransactionsList` `hasLoan`) now `LoanMath.hasLoan`; B05 default in `TransactionEditor`.

## 3. Contracts published

Rust module `urbudget_core::accounts` (`crates/urbudget-core/src/accounts.rs`):
- Predicates: `kind_for_type`, `is_liability`, `is_loan_type`, `imported_type`, `chosen_type`, `account_type(a, balance)`, `Section {Cash, Credit, Tracking, Closed}` + `section(a)`, `purchase_eligible(a)`, `payment_source(a)`, `card_destination(b, a)`, `has_terms(b, id)`, `loan_capable(b, a, balance)`, `balances(b)`.
- `view(b) -> View {accounts: [AccountView], sections: [SectionView {section, total, accountIds}], includedTotal, purchaseDefault}`; `AccountView` keys `id, accountType, kind, section, archived, onBudget, inNetWorth, paymentSource, cardDestination, purchaseEligible, loanCapable, balance`.
- `BalanceMode` (`"owed" | "positive" | "signed"`), `signed_opening(entered, mode, legacy_negates)`.
- `NewAccount` / `create`; `AccountUpdate` / `update` (deny unknown fields); `Impact` / `update_impact` (`paymentCategory: [id, name]?`, `paymentCategoryAdded`, `loanCapableBefore`, `loanCapableAfter`, `loanTerms`, `schedules`).
- **Hook for brief 05:** `lifecycle_impact(b, account_id) -> Vec<schedule id>` (schedules that touch the account), already folded into `Impact.schedules`. 05 extends it with loan-plan and payment-source removal effects.
- **Hook for brief 01:** `preserve_imported_types(next, source)` called in `fresh_start::prepare`.
- `move_within_section(accounts, id, neighbour, after, expected) -> Option<Vec<id>>`.
- `PurchaseContext {existing, draft, scope, previous}` + `purchase_account(b, ctx)`.
- `CardPayment {id, cardId, fromId, amount (>0), date, memo, status?, through?, revision?}` + `card_payment`; `CardPaymentPreview {cardId, cardEligible, sources, defaultSource, owed, aside, revision}` + `card_payment_preview(b, card, from?, month?)`; `payment_revision`.

Engine methods (`crates/urbudget-core/src/commands.rs`; all budget-changing ones listed in `changes_budget`, so mobile runtime and Android FFI reach them): apply `cardPayment`, `accountCreate`, `accountUpdate`; read `accountView`, `accountUpdatePreview`, `cardPaymentPreview` (`cardId`, `fromId?`, `month?`), `purchaseAccount`.

Error prefixes: `Invalid card payment: …`, `Invalid account: …`, `Invalid account edit: …`, `Invalid purchase context: …`; stale preview `CONFLICT: The budget changed. Reload it before saving your edit.`; same-kind rule `Create a new account to change how {name} affects your budget.`; card and source refusals (inventory rows).

Tauri (`desktop/src-tauri/src/lib.rs`): `card_payment(payment)`, `account_create(account)`, `account_update(change)` (change), `account_update_preview(change)` (read). Desktop bridge `api.cardPayment`, `api.accountCreate`, `api.accountUpdate`, `api.accountUpdatePreview`.

Desktop `desktop/src/accounts.ts`: `onBudget`, `NavSection`, `NAV_SECTIONS`, `navSection`, `purchaseEligible`, `paymentSource`, `cardDestination`, `hasTerms`, `loanCapable`, `moveWithinSection`, `inOrder`, `PurchaseContext`, `purchaseAccount`, `BalanceMode`, `signedOpening`, `ReportGroupId`, `reportGroupOf`, `accountChange(before, after)`, request types `CardPaymentRequest`, `NewAccountRequest`, `AccountUpdateRequest`, `AccountUpdateImpact`. `Sidebar.tsx` `foldedSections(budgetId)`, prop `onSetArchived`.

Android `AccountTypes.kt`: `section`, `purchaseEligible`, `paymentSource`, `cardDestination(account, paymentAccounts)`, `paymentAccounts(budget)`, `paymentSources(budget, card)`, `moveWithinSection(accounts, id, neighbour, after, shown?)`, `purchaseAccount(accounts, existing, draft, scope, previous)`, `signedOpening(entered, mode)`; `BudgetViewModel.saveAccountChange(method, params, loan?, removeLoan, onSuccess)`.

iOS `AccountTypes.swift`: `section`, `purchaseEligible`, `paymentSource`, `paymentAccounts(budget)`, `cardDestination(account, paymentAccounts:)`, `paymentSources(budget, card:)`, `moveWithinSection(_:id:neighbour:after:shown:)`, `purchaseAccount(_:existing:draft:scope:previous:)`, `signedOpening(_:mode:)`.

Shared fixture `shared/fixtures/accounts.json`: cases `c01`, `x20` (+ `afterFreshStart`), `c02` (24 create/setup cases), `c04` (9 moves), `b05` (17 contexts). Loaded by Rust, desktop, Android (test resources from `../shared/fixtures`) and iOS (test bundle resource).

## 4. Shared-file edits

Rust
- `crates/urbudget-core/src/lib.rs`: `pub mod accounts;` (one line).
- `crates/urbudget-core/src/fresh_start.rs`: one line in `prepare` after the currency check, `crate::accounts::preserve_imported_types(&mut next, source);`.
- `crates/urbudget-core/src/setup.rs`: `AccountAnswer.balance_mode` (serde `balanceMode`, optional) and `assemble` computing `opening_balance` with `accounts::signed_opening`.
- `crates/urbudget-core/src/commands.rs`: import `accounts`; three names in `changes_budget`; three apply arms; four read arms; the two method-list tests extended.
- `desktop/src-tauri/src/lib.rs`: four commands and their registration after `unreimburse_transaction`.

Desktop
- `App.tsx`: imports; guide import, keep-up and bank import default via `purchaseAccount`; account form save via `accountUpdate` / `accountCreate`; Sidebar `onSetArchived`; CardPaymentForm `onAddAccount` and pay via `cardPayment`.
- `forms.tsx` (03a's shared form): AccountForm balance mode and save shape; TransactionForm default `purchaseAccount`, `outside()` (onBudget) for category/split boundary, placeholder option; ScheduleDialog default.
- `TransactionRow.tsx`: all-register new row default and placeholder option.
- `Reports.tsx`: account filter groups by `reportGroupOf`, forecast filter on the `budget` group (08's file).
- `reports/Overview.tsx`: spendable = `purchaseEligible` (08's file).
- `transfers.ts`: card flag needs both sides in the budget.
- `ActivityPopover.tsx`: `onBudget` from accounts.ts.
- `Planning.tsx`: `hasLoan` = `loanCapable` (06's entry point).
- `Register.tsx`: Make a payment via `cardDestination`.
- `BudgetInspector.tsx`: Make a payment via `cardDestination`.
- `styles.css` `.balance-mode`; `setup.css` `.setup-cell > .segmented`; `setup.test.ts` expectations gain `balanceMode`.

Android
- `ui/TransactionsScreen.kt` (03a): default account via `purchaseAccount`; register Make payment via `cardDestination`.
- `ui/App.kt`: `CardPaymentSheet(addAccount = …)`.
- `BudgetViewModel.kt`: `saveAccountChange`.
- `ui/BudgetSheets.kt`: category sheet Make a payment gated on `cardDestination`; `AccountTypes` import.
- `res/values/strings.xml`: `<!-- Brief 02 -->` block, four keys.

iOS
- `Screens/Transactions/TransactionEditor.swift` (03a): default account via `purchaseAccount`.
- `Screens/Transactions/TransactionsList.swift`: register `hasLoan` → `LoanMath.hasLoan`; Make a payment via `cardDestination`.
- `Screens/Budget/CategorySheet.swift`: Make a payment gated on `cardDestination`.
- `Screens/Planning/PlanningMath.swift`: `PlanningCardMath.opening` sources via `paymentSources`.
- `ios/project.yml` and `UrBudget.xcodeproj/project.pbxproj`: `AccountRulesTests.swift` (four entries) and `shared/fixtures/accounts.json` as a test resource (four entries). `xcodegen` not run.

## 5. Checks

Screens were not driven in this wave (rules forbid driving simulators, emulators and the desktop app), so every "screen capture" item of the brief's completion evidence is **unexecuted**.

| Check | Rust | Desktop | Android | iOS | Notes |
| --- | --- | --- | --- | --- | --- |
| C01 | passed (`c01_sections_membership_and_totals_match_the_fixture`: sections Cash 150000, Credit −40000, Tracking 70000, Closed −5000, included 175000, Ready to Assign 150000, forecast ids, card sources) | passed (`accountRules.test.tsx` C01) | passed (`AccountRulesTest.c01…`) | passed (`AccountRulesTests.testC01…`) | |
| C02 | passed (create and setup routes, 300 / −300 / zero / positive card credit, legacy payloads, overflow; signed edits and imported credit never flipped) | passed (helper vs fixture, form sends size + mode, setup sends mode and adds a positive card as a credit) | passed (helper vs fixture); form path unexecuted on device | passed (helper vs fixture; `AccountEngineTests` creates 30000 hundredths with Money owed → −30000 and −2500 with Positive balance → +2500 through the engine) | Sign-preview screen capture unexecuted. |
| C03 | passed (only open budget cash; zero income; 300 of reserve used; cleared status kept; dated ahead scheduled and retry idempotent; stale off-budget / renamed (CONFLICT) / closed source / closed card refused before change) | passed (sources, empty state with Add account) | passed (`paymentSources`); sheet unexecuted on device | passed (sources; engine refuses an off-budget source with the revision unchanged; payment has no category line and Ready to Assign and income are unchanged) | |
| C04 | passed (fixture: within-section moves keep other slots, cross-section refused, stale `expected` refused) | passed (fixture; sidebar headings Cash/Credit/Tracking/Closed; Move down stays in Cash; old collapse migrated once) | passed (fixture) | passed (fixture) | YNAB refresh order and sync merge order: code unchanged (moves rewrite only the flat order); existing `sync_merge` test `the_order_of_records_follows_the_side_that_moved_them` passed in the Rust suite. No new test of the refresh path: **unexecuted**. Phone collapse memory unchanged. |
| C05 | passed (rename + clear limit is one patch, undo restores both; same-named unrelated category untouched; kept limit; kind not editable; close/reopen/type change; orphan payment category; net-worth flag) | passed (close from sidebar is one engine edit, undo reopens; `accountChange` sends only name + `creditLimit: null`) | engine path covered by Rust; dialog unexecuted on device | passed (`AccountEngineTests`: limit set, rename + clear limit, payment category renamed by id, undo restores limit and name) | "Review competing names for one account once" (sync conflict review) not built: see 8. |
| C06 | passed (`c06_only_a_real_tracked_debt_offers_new_loan_details`; after Fresh Start in X20; type change rechecks `loanCapable`) | passed via X20 tests (`loanCapable` false for the imported tracked card) | passed (`c06…`) | passed (`testC06…`, `testX20…`) | Fixed iOS Accounts and register loan entry (any tracking liability counted before). |
| X20 | passed (`fresh_start::create` and `prepare` with stripped source keep `creditCard`, no loan, membership kept) | passed (type, kind, no loan; rename sends only the name) | passed | passed | Screen capture of first-account choice unexecuted. |
| B05 | passed (17 fixture contexts) | passed (fixture; TransactionForm starts in checking with a card stored first, asks when none qualifies) | passed (fixture) | passed (fixture) | |

Expected failures (missing translations only, by key; catalogs are the localization pass's):
- Rust `i18n` test: `"{card} can't take a card payment here: it needs to be an open credit card in your budget, with its payment category."`, `"Pay {card} from an open cash account in your budget. {account} isn't one."`.
- Desktop `src/i18n/catalog.test.ts` (13 languages): missing `Add a cash account in your budget to pay the card from.`, `Credit`, `Money owed`, `Positive balance`, `Starts at {amount}`; `Budget accounts` becomes unused.
- Android `StringResourcesTest.everyStringIsTranslated`: `account_balance_owed`, `account_balance_positive`, `account_balance_starts`, `card_payment_no_source`.
- iOS: none (new English lives in Swift source; `Localizable.xcstrings` left untouched as the rules require).

Timing flake seen once: desktop `src/BackToReport.test.tsx` "shows no way back on an account opened from the sidebar…" timed out at 5 s in one full run; passed in the other full run and 3 of 3 isolated runs.

## 6. Tests run

| Area | Command | Result |
| --- | --- | --- |
| Rust | `cd crates && CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` | 1,067 passed, 1 failed (i18n, expected), 2 ignored (baseline 1,055); `accounts::` 13/13 |
| Tauri | `cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml` | finished, exit 0 (one existing warning in `src/updates.rs`) |
| Desktop | `cd desktop && npx tsc --noEmit -p tsconfig.json` | clean |
| Desktop | `npx vitest run` | 1,205 passed, 13 failed (catalog, expected), 1,218 total (baseline 1,203 passed) |
| Android | `bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` (JDK 21) | 622 tests, 1 failed (`StringResourcesTest`, expected) (baseline 615); `AccountRulesTest` 7/7 |
| iOS | `xcodebuild … -destination id=<UrBudget-02, iPhone 17, iOS 27> -derivedDataPath build/dd … test` | 423 tests, 0 failures (baseline 415); `AccountRulesTests` 7/7, `AccountEngineTests` 1/1 |

## 7. UI references

| Surface | Reference | Reused | New |
| --- | --- | --- | --- |
| Desktop account form balance mode | `Reimburse.tsx`, `MoneyPopovers.tsx` `segmented small` radiogroup | segmented control, `aria-checked`, existing tokens; preview in `.balance-mode` (secondary text, tabular numbers) | `.balance-mode` layout rule only |
| Desktop setup walkthrough card mode | same `segmented small`, inside `.setup-cell` | control as above | `.setup-cell > .segmented` spacing |
| Desktop sidebar sections | existing `account-section-title` headings and fold buttons in `Sidebar.tsx` | headings, fold, Move up/down menu | none |
| Desktop card payment empty state | existing form `.help` text and `link-button` (as `ActivityPopover.tsx`, `BankSync.tsx`) | text + link button; select disabled with placeholder | none |
| Android account dialog | `Segmented` (`ui/Design.kt`, used in `Reimburse.kt`) | segmented, `Field`, small secondary preview text | none |
| Android card payment sheet | `Notice` (`ui/Design.kt`) with action | notice with `account_add` action | none |
| iOS account form | segmented `Picker` (`ScheduleEditor.swift` Direction, `PayeesView.swift`) | `.pickerStyle(.segmented)` in the balance section, footnote preview with `Color.urNegative` for owed | none |
| iOS card payment sheet | `Notice(text:tone:action:)` (`AssistantView.swift`, `ReimburseSheet.swift`) | info notice with Add account opening the existing `AccountForm` | none |

RTL, dark mode and large text follow from the reused components; amounts go through the existing formatters (`money`, `Money.format`). Not checked on screen (unexecuted).

## 8. Outstanding work and dependencies

- **Brief 05 (occurrences and posting):** closing an account or removing a payment source does not yet show one approval with its schedule, loan-plan and transfer impacts. The engine reports them (`accountUpdatePreview` → `Impact.schedules`, `loanTerms`, `loanCapableBefore/After`; hook `accounts::lifecycle_impact`), and desktop has `api.accountUpdatePreview`, but no client calls it yet. 05 decides what closing does to schedules; then each client shows the preview before `accountUpdate`.
- **Brief 01 (edit boundary):** `cardPayment`, `accountCreate`, `accountUpdate` go through the existing change path (desktop `model.transform`, Android `editThenCommands` with the whole-budget guard for these methods, iOS `store.committing` with the original record verified). Move them onto 01's edit shape when it lands. Android's whole-budget guard can refuse an account edit after any concurrent change: acceptable now, narrower with 01. 01 also integrates the Fresh Start hook (already called).
- **Card payment revision:** clients compute sources locally and rely on the engine's eligibility recheck; none passes `cardPaymentPreview.revision` yet, so a renamed payment category between opening and paying is not refused on clients (it is when `revision` is sent). Optional follow-up.
- **C05 competing-name review** (sync conflict on an account name, applied to its payment category together): not built; belongs with 01's sync review.
- **C04 YNAB refresh** order after a within-section move: not separately tested (unexecuted).
- **Brief 08 (reports):** Android `ReportMath` (~L707) and iOS `ReportMath` (~L876) still group accounts by kind; desktop now groups by membership (`reportGroupOf`). Filtered report for a non-tracking off-budget source: desktop done in code, phones pending 08; capture unexecuted.
- **Brief 03a (entry):** B05 call sites are in; the transfer boundary still uses kind instead of membership on Android `TransactionsScreen.kt` (~L1064), iOS `TransactionEditor.swift` (~L100) and desktop `TransactionRow.tsx` `needsCategory` (see 9).
- **Localization pass:** translate the inventory rows; drop `Budget accounts` from desktop catalogs; mark the iOS key "Enter what you owe, with or without a minus sign." stale.
- **Screen evidence** (sign preview, filtered report, first-account choice, Fresh Start membership and type): unexecuted, for the lead's device pass.
- iOS `BudgetStore.saveAccount` is now unused (left in place).

## 9. Defects found elsewhere

- Android `ui/TransactionsScreen.kt` ~L1064, iOS `Screens/Transactions/TransactionEditor.swift` ~L100 and desktop `TransactionRow.tsx` `needsCategory`: the budget-boundary transfer test uses `kind == tracking`, so a cash account set outside the budget is treated as inside (category asked for / split boundary wrong). Engine validation still rejects an invalid save. Owner 03a.
- iOS `TransactionsList.swift` ~L81: the register marks a transfer as a card payment when the other side is any credit account, without checking membership (desktop `transfers.ts` now checks both sides). Owner 03a/08.
- Android `ReportMath.kt` ~L707 and iOS `ReportMath.swift` ~L876: account filter groups by kind, so an off-budget cash account appears under the budget group. Owner 08.
- Before this branch, iOS Accounts and the iOS register offered loan details for any tracking liability, including imported tracking cards and lines of credit (fixed here, C06).
- Before this branch, the Budget page's payment category offered Make a payment for an off-budget card on the desktop, and for a closed or off-budget card on Android and iOS (fixed here: `70f47e55` desktop and Android, `945fbfc2` iOS).
