# Inventory · iOS string catalog (I-ios-catalog)

[Format](../../../plans/2026-12-17-implementation/gemini-localization.md#inventory) · [Tracker](../../../plans/2026-12-17-implementation/tracker.md) (I-ios-catalog, V-ios-plural) · [Integer formats found first](ios-integer-formats.md)

The strings the iPhone, iPad and widget code uses but the String Catalogs lacked, and the counts
given English plural forms, for the translators. **English only:** every key below is missing
in all 13 other languages, and `node ios/scripts/check-translations.mjs` lists the 396 added
keys as missing (5,161 problems: 13 languages × 397 keys, `%lld loans` from V-ios-plural
included). Arabic needs all six plural forms (zero, one, two, few, many, other) on every
plural key; Polish and Russian one, few, many and other; the rest as `check-translations.mjs`
says.

**The 13 existing entries in [Plural forms](#plural-forms-27) need the translators too, and no
check will list them:** each already has a single-form translation in all 13 languages, which
`check-translations.mjs` accepts. Their English now has plural forms; give each language the
forms its grammar needs (Arabic's six, Polish and Russian's four) where the number changes
the words.

## How the list was made

- **Extraction:** a Debug build of the `UrBudget` scheme for the Simulator (Xcode 27.1) with
  `SWIFT_EMIT_LOC_STRINGS=YES`, as `project.yml` sets for the app and the widget extension:
  115 `.stringsdata` files (107 from the app, App Intents metadata included, 8 from the widget
  extension, which compiles the shared `Widgets/` and `Core/` files with `WIDGET_EXTENSION`).
  The test bundle's file is left out. The code a Debug Simulator build skips (macOS and Release-only branches)
  holds no strings.
- **Cross-check:** `xcodebuild -exportLocalizations -exportLanguage en` lists the same 396
  Localizable keys, adds `CFBundleName` for `InfoPlist`, and nothing for `AppShortcuts`. It is
  also the only source for Info.plist strings, which the compiler doesn't write.
- **Entries as Xcode writes them** (`xcstringstool sync`, identical to the export): an empty
  entry when the key is its own English; for a key with several arguments, English with
  positional arguments (`%1$@ on %2$@`, state `new`); the code's comment where it gives one
  (only `%@ › %@` does). Plural forms are written as the catalog's other plural entries are
  (`%lld loans`, `%lld years %lld months`): a whole-string plural for one argument, a
  substitution on the counting argument otherwise, state `translated`.
- **December or older:** the Swift literal at each place the compiler names, searched with
  `git grep -F` at `6353eee2`, the December base, and with `git log -S` after it. "December"
  names the oldest commit after the base that added the literal.
- The empty key, used by `Text("")` and an alert with no title yet (`AccountsView.swift`,
  `AmountPrivacyViews.swift`, `Pickers.swift`), is left out: there is nothing to translate, and
  an empty translation would fail `check-translations.mjs` forever.

## Counts

| Table | Keys the code uses | In the catalog before | Added | Plural forms given | Stale |
| --- | --- | --- | --- | --- | --- |
| Localizable | 3,223 (and the empty key) | 2,915 | 395 (391 December, 4 older) | 27 (14 added keys, 13 existing) | 87 |
| InfoPlist | 10 | 9 | 1 (`CFBundleName`, older) | 0 | 0 (Xcode 27 marks 2, both used: see [Stale](#stale-entries-kept)) |
| AppShortcuts | 2 phrases | 2 | 0 | 0 | 0 (Xcode 27 marks 1, used) |

The December keys came with these commits: `4ae420a6` payoff experience (138), `f57441f3` edit
review (38), `116af0bc` loan repairs (32), `88cb1b8b` payees and category delete (27),
`9cb2209d` Forecast treatment (24), `dc632e6e` linked loan goals and due now (22), `5601d8c9`
hidden amounts (21), `eb554c8c` saved views (18), `c64c0b6e` subcategories (15), `30affc46`
import suggestions (11), `0631d721` loan screens (10), `c1590d45` late bills on widgets (9),
`daa0921b` sync conflicts (6), and 20 more over 10 smaller commits. The older ones: `Ready to
Assign` (in `AccountSyncView.swift` at the base, missing since), the Envelopes widget's three
parameter summaries, and `CFBundleName`. The widget strings the first list called older
(`%lld more bills short`, `Due in the next %lld days.` and the like) are December's
(`c1590d45`).

## Plural forms (27)

| Key | English | Change | Table | Swift file | New in |
| --- | --- | --- | --- | --- | --- |
| `%lld payee defaults` | one `%lld payee default`; other `%lld payee defaults` | added now | Localizable | `UrBudget/Screens/Budget/CategorySheet.swift:1323` | December (88cb1b8b) |
| `%lld lines get the subcategory.` | one `%lld line gets the subcategory.`; other `%lld lines get the subcategory.` | added now | Localizable | `UrBudget/Screens/Budget/CategorySheet.swift:1266` | December (88cb1b8b) |
| `%lld lines get the subcategory; %lld can't have one and stay %@'s own.` | `%1$#@lines@ the subcategory; %2$#@kept@ %3$@'s own.`; `lines` (argument 1): one `%arg line gets`, other `%arg lines get`; `kept` (argument 2): one `%arg can't have one and stays`, other `%arg can't have one and stay` | added now | Localizable | `UrBudget/Screens/Budget/CategorySheet.swift:1265` | December (88cb1b8b) |
| `%lld estimated charges are removed.` | one `%lld estimated charge is removed.`; other `%lld estimated charges are removed.` | added now | Localizable | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1081` | December (4ae420a6) |
| `%lld subcategories` | one `%lld subcategory`; other `%lld subcategories` | added now | Localizable | `UrBudget/UI/Pickers.swift:193` | December (c64c0b6e) |
| `%lld archived` | one `%lld archived`; other `%lld archived` | added now | Localizable | `UrBudget/Screens/Budget/SubcategoriesView.swift:98` | December (c64c0b6e) |
| `%lld due since %@` | `%1$#@due@ since %2$@`; `due` (argument 1): one `%arg due`, other `%arg due` | added now | Localizable | `UrBudget/Screens/Reports/ReportModels.swift:2995` | December (dc632e6e) |
| `%lld more bills short` | one `%lld more bill short`; other `%lld more bills short` | added now | Localizable | `UrBudget/Widgets/WidgetModel.swift:622` | December (c1590d45) |
| `%lld more` | one `%lld more`; other `%lld more` | added now | Localizable | `UrBudget/Widgets/WidgetViews.swift:761` | December (c1590d45) |
| `Due in the next %lld days.` | one `Due in the next %lld day.`; other `Due in the next %lld days.` | added now | Localizable | `UrBudget/Widgets/WidgetModel.swift:624` | December (c1590d45) |
| `A scheduled bill due in the next %lld days whose category doesn't have enough yet` | one `A scheduled bill due in the next %lld day whose category doesn't have enough yet`; other `A scheduled bill due in the next %lld days whose category doesn't have enough yet` | added now | Localizable | `UrBudget/Widgets/WidgetSettingsView.swift:31` | December (c1590d45) |
| `Nothing overspent, and bills due in the next %lld days have what they need.` | one `Nothing overspent, and bills due in the next %lld day have what they need.`; other `Nothing overspent, and bills due in the next %lld days have what they need.` | added now | Localizable | `UrBudget/Widgets/WidgetViews.swift:967` | December (c1590d45) |
| `Paid off %@: %lld payments, the last %@, with %@ of interest.` | `Paid off %1$@: %2$#@payments@, the last %3$@, with %4$@ of interest.`; `payments` (argument 2): one `%arg payment`, other `%arg payments` | added now | Localizable | `UrBudget/Screens/Planning/LoanPayoffViews.swift:726` | December (4ae420a6) |
| `Its %lld cost lines (%@) become one charge on the loan, kept as the statement's record; the payment becomes one transfer.` | `Its %1$#@lines@ (%2$@) become one charge on the loan, kept as the statement's record; the payment becomes one transfer.`; `lines` (argument 1): one `%arg cost line`, other `%arg cost lines` | added now | Localizable | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1073` | December (4ae420a6) |
| `%lld already imported` | one `%lld already imported`; other `%lld already imported` | English plural added to the existing entry | Localizable | `UrBudget/Screens/Imports/BankReview.swift:130` | older (in the catalog at 6353eee2) |
| `%lld renamed by your payee rules` | one `%lld renamed by your payee rules`; other `%lld renamed by your payee rules` | English plural added to the existing entry | Localizable | `UrBudget/Screens/Imports/BankReview.swift:131` | older (in the catalog at 6353eee2) |
| `%lld selected` | one `%lld selected`; other `%lld selected` | English plural added to the existing entry | Localizable | `UrBudget/Screens/Budget/ArrangeCategories.swift:274`, `UrBudget/Screens/Transactions/TransactionsList.swift:500` | older (in the catalog at 6353eee2) |
| `%lld budget, %lld credit, %lld tracking` | `%1$#@budget@, %2$#@credit@, %3$#@tracking@`; `budget` (argument 1): one `%arg budget`, other `%arg budget`; `credit` (argument 2): one `%arg credit`, other `%arg credit`; `tracking` (argument 3): one `%arg tracking`, other `%arg tracking` | English plural added to the existing entry | Localizable | `UrBudget/Screens/Imports/YnabImportView.swift:501` | older (in the catalog at 6353eee2) |
| `%lld of %lld requests used today` | `%1$lld of %2$#@requests@ used today`; `requests` (argument 2): one `%arg request`, other `%arg requests` | English plural added to the existing entry | Localizable | `UrBudget/Screens/Imports/BankConnectionsView.swift:214` | older (in the catalog at 6353eee2) |
| `Through %@ · %lld of %lld requests today` | `Through %1$@ · %2$lld of %3$#@requests@ today`; `requests` (argument 3): one `%arg request`, other `%arg requests` | English plural added to the existing entry | Localizable | `UrBudget/Screens/Imports/BankConnectionsView.swift:332` | older (in the catalog at 6353eee2) |
| `%lld of %lld tasks done` | `%1$lld of %2$#@tasks@ done`; `tasks` (argument 2): one `%arg task`, other `%arg tasks` | English plural added to the existing entry | Localizable | `UrBudget/Screens/Budget/GuideLearn.swift:100` | older (in the catalog at 6353eee2) |
| `%lld · %lld paused` | `%1$lld · %2$#@paused@`; `paused` (argument 2): one `%arg paused`, other `%arg paused` | English plural added to the existing entry | Localizable | `UrBudget/Screens/Planning/SchedulesView.swift:181` | older (in the catalog at 6353eee2) |
| `Categorize these 200 of the %lld new transactions in %@.` | `Categorize these 200 of the %1$#@count@ in %2$@.`; `count` (argument 1): one `%arg new transactions`, other `%arg new transactions` | English plural added to the existing entry | Localizable | `UrBudget/Screens/Assistant/AssistantPresentation.swift:1094` | older (in the catalog at 6353eee2) |
| `Checked %lld category months against YNAB's plan: every amount matches.` | one `Checked %lld category month against YNAB's plan: every amount matches.`; other `Checked %lld category months against YNAB's plan: every amount matches.` | English plural added to the existing entry | Localizable | `UrBudget/Screens/Imports/YnabImportView.swift:506` | older (in the catalog at 6353eee2) |
| `Enter all %lld due` | one `Enter all %lld due`; other `Enter all %lld due` | English plural added to the existing entry | Localizable | `UrBudget/Screens/Planning/SchedulesView.swift:111` | older (in the catalog at 6353eee2) |
| `Entered the %lld schedules that were due.` | one `Entered the %lld schedule that was due.`; other `Entered the %lld schedules that were due.` | English plural added to the existing entry | Localizable | `UrBudget/Screens/Planning/SchedulesView.swift:108` | older (in the catalog at 6353eee2) |
| `Only the first 200 of %lld selected transactions are attached.` | one `Only the first 200 of %lld selected transactions are attached.`; other `Only the first 200 of %lld selected transactions are attached.` | English plural added to the existing entry | Localizable | `UrBudget/Screens/Assistant/AssistantView.swift:1252` | older (in the catalog at 6353eee2) |

Where English reads the same in both forms (`%lld selected`, `%lld archived`, `%lld already
imported`, `%lld due since %@`) the forms are identical on purpose: the word agrees with the
number in other languages. `Categorize these 200 of the %lld new transactions in %@.` uses the
substitution name `count`, as its 13 translations already do. `Due in the next %lld days.` and
the other bill windows are 3, 7 or 14 days, and `Enter all %lld due` and `Entered the %lld
schedules…` show only for two or more, so their English singular never shows; the forms are
for the languages whose plural changes at 3, 7, 14 or 21.

## Decided against plural forms

Integer formats that name a position or label a figure, where no word changes with the number:

- Positions: `Page %lld of %lld`, `Task %lld of %lld`, `%lld of %lld`, `%lld / %lld`, `Photo %lld`,
  `Remove split line %lld`, `Split %lld` (the split line's number), `Q%lld %@` (a quarter),
  `%lld. %@` (a numbered debt in the comparison, added now without plural forms).
- A figure after a label: `Done (%lld)`, `Payees (%lld)`, `Import rules (%lld)`, `Split (%lld)`,
  `Scheduled · %lld`, `Average %@ · Share %@ · Months %lld`, `Fixes applied: %lld of %lld. Not applied: %@`,
  `%lld / 4,000` (characters typed), `%lld` alone, `Target %lld%% funded` (a percentage).
- A bare number after a verb: `Import %lld`, `Categorize %lld`, `Show all %lld`, `Apply %lld of %lld`,
  `Apply %lld of %lld to the import`.
- Stale, not touched: `%lld of %lld done`, `%lld of %lld days with spending. The Biggest days list opens each day's transactions.`

## Keys added: Localizable (395)

`Plural` is `yes` where the entry has English plural forms. File and line as of this branch.

| Key | English | Plural | Comment | Swift file | New in |
| --- | --- | --- | --- | --- | --- |
| `Amounts are hidden. Show them to compare the versions.` | `Amounts are hidden. Show them to compare the versions.` |  |  | `UrBudget/Screens/Imports/YnabImportView.swift:417`, `UrBudget/Screens/Sync/AccountSyncView.swift:862` | December (5601d8c9) |
| `Due date` | `Due date` |  |  | `UrBudget/Screens/Sync/AccountSyncView.swift:956` | December (daa0921b) |
| `Forecast treatment` | `Forecast treatment` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:871`, `UrBudget/Screens/Budget/CategorySheet.swift:882`, `UrBudget/Screens/Sync/AccountSyncView.swift:899` | December (9cb2209d) |
| `Subcategory` | `Subcategory` |  |  | `UrBudget/Screens/Planning/PayeesView.swift:687`, `UrBudget/Screens/Sync/AccountSyncView.swift:900`, `UrBudget/Widgets/WidgetIntents.swift:236` | December (88cb1b8b) |
| `Loans paid from this category` | `Loans paid from this category` |  |  | `UrBudget/Screens/Sync/AccountSyncView.swift:901` | December (daa0921b) |
| `Scheduled loan payment` | `Scheduled loan payment` |  |  | `UrBudget/Screens/Sync/AccountSyncView.swift:902` | December (daa0921b) |
| `Payoff plan` | `Payoff plan` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:671`, `UrBudget/Screens/Sync/AccountSyncView.swift:903`, `UrBudget/Screens/Sync/AccountSyncView.swift:930` | December (4ae420a6) |
| `Ask before reconciled entries change` | `Ask before reconciled entries change` |  |  | `UrBudget/Screens/Accounts/AccountsView.swift:531`, `UrBudget/Screens/Sync/AccountSyncView.swift:904` | December (f57441f3) |
| `Paid from %@` | `Paid from %@` |  |  | `UrBudget/Screens/Sync/AccountSyncView.swift:929` | December (daa0921b) |
| `No payoff plan` | `No payoff plan` |  |  | `UrBudget/Screens/Sync/AccountSyncView.swift:925` | December (daa0921b) |
| `%@: no loans` | `%@: no loans` |  |  | `UrBudget/Screens/Sync/AccountSyncView.swift:917` | December (daa0921b) |
| `Ready to Assign` | `Ready to Assign` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1292`, `UrBudget/Screens/Sync/AccountSyncView.swift:949` | older (in AccountSyncView.swift at 6353eee2) |
| `Close %@?` | `Close %@?` |  |  | `UrBudget/Screens/Accounts/AccountsView.swift:341`, `UrBudget/Screens/Accounts/AccountsView.swift:451` | December (f57441f3) |
| `Reopen %@?` | `Reopen %@?` |  |  | `UrBudget/Screens/Accounts/AccountsView.swift:341`, `UrBudget/Screens/Accounts/AccountsView.swift:451` | December (f57441f3) |
| `Change the type of %@?` | `Change the type of %@?` |  |  | `UrBudget/Screens/Accounts/AccountsView.swift:452` | December (f57441f3) |
| `Starts at %@` | `Starts at %@` |  |  | `UrBudget/Screens/Accounts/AccountsView.swift:499` | December (945fbfc2) |
| `Money owed` | `Money owed` |  |  | `UrBudget/Screens/Accounts/AccountsView.swift:494` | December (945fbfc2) |
| `Positive balance` | `Positive balance` |  |  | `UrBudget/Screens/Accounts/AccountsView.swift:495` | December (945fbfc2) |
| `Changing, deleting or undoing a reconciled entry in this account first shows what changes, with the balance and cleared balance before and after.` | `Changing, deleting or undoing a reconciled entry in this account first shows what changes, with the balance and cleared balance before and after.` |  |  | `UrBudget/Screens/Accounts/AccountsView.swift:535` | December (f57441f3) |
| `Older UrBudget apps don't ask first.` | `Older UrBudget apps don't ask first.` |  |  | `UrBudget/Screens/Accounts/AccountsView.swift:536` | December (1d5a7a7f) |
| `Turning this on needs a newer budget format. You'll be asked before the budget is upgraded.` | `Turning this on needs a newer budget format. You'll be asked before the budget is upgraded.` |  |  | `UrBudget/Screens/Accounts/AccountsView.swift:537` | December (1d5a7a7f) |
| `Amount hidden` | `Amount hidden` |  |  | `UrBudget/Screens/Imports/BankFileImportView.swift:427`, `UrBudget/UI/AmountPrivacyViews.swift:88`, `UrBudget/UI/Keypad.swift:54` | December (5601d8c9) |
| `Show amounts` | `Show amounts` |  |  | `UrBudget/App/UrBudgetApp.swift:890`, `UrBudget/UI/AmountPrivacyViews.swift:96` | December (5601d8c9) |
| `Hide amounts` | `Hide amounts` |  |  | `UrBudget/App/UrBudgetApp.swift:890`, `UrBudget/UI/AmountPrivacyViews.swift:97` | December (5601d8c9) |
| `Chart hidden while amounts are hidden` | `Chart hidden while amounts are hidden` |  |  | `UrBudget/UI/AmountPrivacyViews.swift:147`, `UrBudget/UI/AmountPrivacyViews.swift:154` | December (5601d8c9) |
| `Copy real amounts?` | `Copy real amounts?` |  |  | `UrBudget/UI/AmountPrivacyViews.swift:180` | December (5601d8c9) |
| `Share real amounts?` | `Share real amounts?` |  |  | `UrBudget/UI/AmountPrivacyViews.swift:181` | December (5601d8c9) |
| `Export real amounts?` | `Export real amounts?` |  |  | `UrBudget/UI/AmountPrivacyViews.swift:182` | December (5601d8c9) |
| `Amounts are hidden in the app, but what you copy has the real figures.` | `Amounts are hidden in the app, but what you copy has the real figures.` |  |  | `UrBudget/UI/AmountPrivacyViews.swift:188` | December (5601d8c9) |
| `Amounts are hidden in the app, but what you share has the real figures.` | `Amounts are hidden in the app, but what you share has the real figures.` |  |  | `UrBudget/UI/AmountPrivacyViews.swift:189` | December (5601d8c9) |
| `Amounts are hidden in the app, but the file you export has the real figures.` | `Amounts are hidden in the app, but the file you export has the real figures.` |  |  | `UrBudget/UI/AmountPrivacyViews.swift:190` | December (5601d8c9) |
| `Export` | `Export` |  |  | `UrBudget/UI/AmountPrivacyViews.swift:198` | December (5601d8c9) |
| `Card hidden while amounts are hidden` | `Card hidden while amounts are hidden` |  |  | `UrBudget/Screens/Assistant/AssistantProposalCard.swift:99` | December (5601d8c9) |
| `Show card` | `Show card` |  |  | `UrBudget/Screens/Assistant/AssistantProposalCard.swift:99` | December (5601d8c9) |
| `Steps hidden while amounts are hidden` | `Steps hidden while amounts are hidden` |  |  | `UrBudget/Screens/Assistant/AssistantView.swift:1563` | December (5601d8c9) |
| `Show steps` | `Show steps` |  |  | `UrBudget/Screens/Assistant/AssistantView.swift:1563` | December (5601d8c9) |
| `Reply hidden while amounts are hidden` | `Reply hidden while amounts are hidden` |  |  | `UrBudget/Screens/Assistant/AssistantView.swift:1757`, `UrBudget/Screens/Assistant/AssistantView.swift:1922` | December (5601d8c9) |
| `Show reply` | `Show reply` |  |  | `UrBudget/Screens/Assistant/AssistantView.swift:1757`, `UrBudget/Screens/Assistant/AssistantView.swift:1922` | December (5601d8c9) |
| `Same amount, another payee: choose the matching transaction, or add it as new` | `Same amount, another payee: choose the matching transaction, or add it as new` |  |  | `UrBudget/Screens/Imports/BankReview.swift:83` | December (30affc46) |
| `Same amount, days apart: choose the matching transaction, or add it as new` | `Same amount, days apart: choose the matching transaction, or add it as new` |  |  | `UrBudget/Screens/Imports/BankReview.swift:84` | December (30affc46) |
| `Several transactions could be this one: choose one, or add it as new` | `Several transactions could be this one: choose one, or add it as new` |  |  | `UrBudget/Screens/Imports/BankReview.swift:85` | December (30affc46) |
| `Another row may be the same transaction: choose for each` | `Another row may be the same transaction: choose for each` |  |  | `UrBudget/Screens/Imports/BankReview.swift:86` | December (30affc46) |
| `Already matched to another bank row: choose it again, or add it as new` | `Already matched to another bank row: choose it again, or add it as new` |  |  | `UrBudget/Screens/Imports/BankReview.swift:87` | December (30affc46) |
| `The amounts differ a little: choose the matching transaction, or add it as new` | `The amounts differ a little: choose the matching transaction, or add it as new` |  |  | `UrBudget/Screens/Imports/BankReview.swift:88` | December (30affc46) |
| `Matching would make the transaction a transfer: choose, or add it as new` | `Matching would make the transaction a transfer: choose, or add it as new` |  |  | `UrBudget/Screens/Imports/BankReview.swift:89` | December (30affc46) |
| `Suggested: same payee` | `Suggested: same payee` |  |  | `UrBudget/Screens/Imports/BankReview.swift:97` | December (30affc46) |
| `Suggested: your payee rule` | `Suggested: your payee rule` |  |  | `UrBudget/Screens/Imports/BankReview.swift:98` | December (30affc46) |
| `Suggested: scheduled transaction` | `Suggested: scheduled transaction` |  |  | `UrBudget/Screens/Imports/BankReview.swift:99` | December (30affc46) |
| `Suggested: same transfer` | `Suggested: same transfer` |  |  | `UrBudget/Screens/Imports/BankReview.swift:100` | December (30affc46) |
| `Not saved. Your change is still here to try again.` | `Not saved. Your change is still here to try again.` |  |  | `UrBudget/Core/BudgetStore.swift:618`, `UrBudget/Core/EditReview.swift:21` | December (61b51890) |
| `Edit plan` | `Edit plan` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1438`, `UrBudget/Screens/Budget/CategorySheet.swift:212`, `UrBudget/Screens/Budget/CategorySheet.swift:406`, `UrBudget/Screens/Planning/LoanPayoffViews.swift:602`, `UrBudget/Screens/Planning/LoanPayoffViews.swift:669`, `UrBudget/Screens/Planning/LoanPlannerView.swift:666` | December (dc632e6e) |
| `Set up payoff plan` | `Set up payoff plan` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:214`, `UrBudget/Screens/Planning/LoanPayoffViews.swift:602`, `UrBudget/Screens/Planning/LoanPayoffViews.swift:669`, `UrBudget/Screens/Planning/LoanPlannerView.swift:666` | December (4ae420a6) |
| `Only available money %@` | `Only available money %@` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:378` | December (9cb2209d) |
| `Automatic: %@` | `Automatic: %@` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:872` | December (9cb2209d) |
| `Kept as %@, but not used now: a repeating schedule in this category already counts in the Forecast.` | `Kept as %@, but not used now: a repeating schedule in this category already counts in the Forecast.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1013` | December (9cb2209d) |
| `Kept as %@, but not used now: a loan's payoff plan pays from this category and already counts in the Forecast.` | `Kept as %@, but not used now: a loan's payoff plan pays from this category and already counts in the Forecast.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1014` | December (4291eef0) |
| `Kept as %@, but not used now: the Forecast leaves out hidden categories.` | `Kept as %@, but not used now: the Forecast leaves out hidden categories.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1015` | December (9cb2209d) |
| `Automatic counts it as money set aside, because its group is named for saving.` | `Automatic counts it as money set aside, because its group is named for saving.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1020` | December (9cb2209d) |
| `Automatic counts it as everyday spending, because its group isn't named for saving.` | `Automatic counts it as everyday spending, because its group isn't named for saving.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1021` | December (9cb2209d) |
| `Automatic counts it as everyday spending.` | `Automatic counts it as everyday spending.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1022` | December (9cb2209d) |
| `Your last three months of spending set the Forecast now, so this choice doesn't change it.` | `Your last three months of spending set the Forecast now, so this choice doesn't change it.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1026` | December (9cb2209d) |
| `You typed everyday spending of %@ a month on the Forecast, which it uses instead.` | `You typed everyday spending of %@ a month on the Forecast, which it uses instead.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1029` | December (9cb2209d) |
| `Suggested everyday spending becomes %@ a month.` | `Suggested everyday spending becomes %@ a month.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1033` | December (9cb2209d) |
| `Automatic` | `Automatic` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:883` | December (9cb2209d) |
| `Reset to Automatic` | `Reset to Automatic` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:885` | December (9cb2209d) |
| `Saving removes the Forecast treatment: the Forecast counts this target on its own dates, or not at all.` | `Saving removes the Forecast treatment: the Forecast counts this target on its own dates, or not at all.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:888` | December (9cb2209d) |
| `Saving resets it to Automatic.` | `Saving resets it to Automatic.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:889` | December (9cb2209d) |
| `It has %@.` | `It has %@.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1157` | December (88cb1b8b) |
| `The category or its history changed since you checked. Check the figures again and confirm.` | `The category or its history changed since you checked. Check the figures again and confirm.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1181` | December (88cb1b8b) |
| `%lld payee defaults` | one `%lld payee default`; other `%lld payee defaults` | yes |  | `UrBudget/Screens/Budget/CategorySheet.swift:1323` | December (88cb1b8b) |
| `its assigned money` | `its assigned money` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1326` | December (88cb1b8b) |
| `Uses %@'s subcategory %@.` | `Uses %1$@'s subcategory %2$@.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1253` | December (88cb1b8b) |
| `Restores %@'s archived subcategory %@.` | `Restores %1$@'s archived subcategory %2$@.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1255` | December (88cb1b8b) |
| `Keep %@ as a subcategory of %@` | `Keep %1$@ as a subcategory of %2$@` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1250` | December (88cb1b8b) |
| `Subcategory name` | `Subcategory name` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1257` | December (88cb1b8b) |
| `%lld lines get the subcategory; %lld can't have one and stay %@'s own.` | `%1$#@lines@ the subcategory; %2$#@kept@ %3$@'s own.`; `lines` (argument 1): one `%arg line gets`, other `%arg lines get`; `kept` (argument 2): one `%arg can't have one and stays`, other `%arg can't have one and stay` | yes |  | `UrBudget/Screens/Budget/CategorySheet.swift:1265` | December (88cb1b8b) |
| `%lld lines get the subcategory.` | one `%lld line gets the subcategory.`; other `%lld lines get the subcategory.` | yes |  | `UrBudget/Screens/Budget/CategorySheet.swift:1266` | December (88cb1b8b) |
| `Loan payoff plan` | `Loan payoff plan` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1274` | December (88cb1b8b) |
| `Replace %@'s own target with the loan's` | `Replace %@'s own target with the loan's` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1280` | December (88cb1b8b) |
| `Fund this loan from %@ along with the loans it funds already` | `Fund this loan from %@ along with the loans it funds already` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1283` | December (88cb1b8b) |
| `Fund it from %@` | `Fund it from %@` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1276` | December (88cb1b8b) |
| `Stop funding it from a category` | `Stop funding it from a category` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1277` | December (88cb1b8b) |
| `Set aside for card payments` | `Set aside for card payments` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1297` | December (88cb1b8b) |
| `Before and after, %@` | `Before and after, %@` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1300` | December (fc4dcb79) |
| `Deleted %@. It's a subcategory of %@ now.` | `Deleted %1$@. It's a subcategory of %2$@ now.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1349` | December (88cb1b8b) |
| `Unpaid from earlier months` | `Unpaid from earlier months` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1391` | December (dc632e6e) |
| `Minimum payment` | `Minimum payment` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1394` | December (dc632e6e) |
| `Scheduled extra` | `Scheduled extra` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1397` | December (dc632e6e) |
| `Extra payment (snoozed)` | `Extra payment (snoozed)` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1400` | December (dc632e6e) |
| `Extra payment` | `Extra payment` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1400` | December (dc632e6e) |
| `A minimum payment is past due.` | `A minimum payment is past due.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1404` | December (dc632e6e) |
| `Loan plan` | `Loan plan` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1383`, `UrBudget/Screens/Budget/CategorySheet.swift:1388` | December (dc632e6e) |
| `The loans funded from this category don't match its target. Open the planner to review them.` | `The loans funded from this category don't match its target. Open the planner to review them.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1384` | December (dc632e6e) |
| `%@ held for %@ · %@ free` | `%1$@ held for %2$@ · %3$@ free` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1414` | December (dc632e6e) |
| `This category's target comes from its loan payment plan. Change the plan to change what it asks for.` | `This category's target comes from its loan payment plan. Change the plan to change what it asks for.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1428` | December (dc632e6e) |
| `Open planner for %@` | `Open planner for %@` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1431` | December (dc632e6e) |
| `Open planner` | `Open planner` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1431` | December (dc632e6e) |
| `Archived` | `Archived` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1466`, `UrBudget/Screens/Reports/ReportsView.swift:2277`, `UrBudget/UI/Pickers.swift:218`, `UrBudget/UI/Pickers.swift:243` | December (32796c09) |
| `Spending by subcategory` | `Spending by subcategory` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1472` | December (32796c09) |
| `Activity also counts %@ moved to or from investments, which Spending leaves out.` | `Activity also counts %@ moved to or from investments, which Spending leaves out.` |  |  | `UrBudget/Screens/Budget/CategorySheet.swift:1475` | December (32796c09) |
| `Subcategories` | `Subcategories` |  |  | `UrBudget/Core/EditReview.swift:73`, `UrBudget/Screens/Budget/SubcategoriesView.swift:104`, `UrBudget/Screens/Budget/SubcategoriesView.swift:16`, `UrBudget/Screens/Reports/ReportsView.swift:2270` | December (f57441f3) |
| `Loan payoff plans` | `Loan payoff plans` |  |  | `UrBudget/Core/EditReview.swift:74` | December (f57441f3) |
| `Loan payment details` | `Loan payment details` |  |  | `UrBudget/Core/EditReview.swift:75` | December (f57441f3) |
| `Loan history` | `Loan history` |  |  | `UrBudget/Core/EditReview.swift:76` | December (f57441f3) |
| `Paused loan payments` | `Paused loan payments` |  |  | `UrBudget/Core/EditReview.swift:77` | December (f57441f3) |
| `Asking before reconciled entries change` | `Asking before reconciled entries change` |  |  | `UrBudget/Core/EditReview.swift:78` | December (f57441f3) |
| `Scheduled transactions that use this account stay as they are.` | `Scheduled transactions that use this account stay as they are.` |  |  | `UrBudget/Core/EditReview.swift:112` | December (f57441f3) |
| `Scheduled transactions that use this account stay as they are: %@.` | `Scheduled transactions that use this account stay as they are: %@.` |  |  | `UrBudget/Core/EditReview.swift:115` | December (f57441f3) |
| `Its loan details are kept.` | `Its loan details are kept.` |  |  | `UrBudget/Core/EditReview.swift:118` | December (f57441f3) |
| `Loan details won't be offered for this account type.` | `Loan details won't be offered for this account type.` |  |  | `UrBudget/Core/EditReview.swift:120` | December (f57441f3) |
| `Loan details will be offered for this account type.` | `Loan details will be offered for this account type.` |  |  | `UrBudget/Core/EditReview.swift:123` | December (f57441f3) |
| `Its payment category is renamed %@.` | `Its payment category is renamed %@.` |  |  | `UrBudget/Core/EditReview.swift:127` | December (f57441f3) |
| `A payment category is added for it.` | `A payment category is added for it.` |  |  | `UrBudget/Core/EditReview.swift:129` | December (f57441f3) |
| `Move to the new sync first` | `Move to the new sync first` |  |  | `UrBudget/Core/EditReview.swift:182` | December (f57441f3) |
| `Upgrade %@?` | `Upgrade %@?` |  |  | `UrBudget/Core/EditReview.swift:182` | December (f57441f3) |
| `Change reconciled entries?` | `Change reconciled entries?` |  |  | `UrBudget/Core/EditReview.swift:183` | December (f57441f3) |
| `Later` | `Later` |  |  | `UrBudget/Core/EditReview.swift:165` | December (f57441f3) |
| `Move to the new sync…` | `Move to the new sync…` |  |  | `UrBudget/Core/EditReview.swift:170` | December (f57441f3) |
| `Upgrade this budget` | `Upgrade this budget` |  |  | `UrBudget/Core/EditReview.swift:172` | December (f57441f3) |
| `Save the change` | `Save the change` |  |  | `UrBudget/Core/EditReview.swift:172` | December (f57441f3) |
| `This change uses features that need a newer budget format: %@.` | `This change uses features that need a newer budget format: %@.` |  |  | `UrBudget/Core/EditReview.swift:189` | December (f57441f3) |
| `%@ is synced with the old sync. Before it can use the newer format, your sync account needs to move to the new sync. The move is for your whole account: devices too old for the new sync stop syncing until they're updated.` | `%@ is synced with the old sync. Before it can use the newer format, your sync account needs to move to the new sync. The move is for your whole account: devices too old for the new sync stop syncing until they're updated.` |  |  | `UrBudget/Core/EditReview.swift:191` | December (f57441f3) |
| `Until then, %@ stays in its current format and you can keep editing it. To finish, choose Move to the new sync (or Account & sync, then Move to the new sync), then make your change again.` | `Until then, %@ stays in its current format and you can keep editing it. To finish, choose Move to the new sync (or Account & sync, then Move to the new sync), then make your change again.` |  |  | `UrBudget/Core/EditReview.swift:192` | December (f57441f3) |
| `After the upgrade, %@ can be edited only with this release of UrBudget or a later one.` | `After the upgrade, %@ can be edited only with this release of UrBudget or a later one.` |  |  | `UrBudget/Core/EditReview.swift:195` | December (f57441f3) |
| `Update UrBudget on your other devices to keep syncing this budget. Undoing this change will not undo the format update.` | `Update UrBudget on your other devices to keep syncing this budget. Undoing this change will not undo the format update.` |  |  | `UrBudget/Core/EditReview.swift:196` | December (f57441f3) |
| `A backup is made first. If one of your devices can't update yet, choose Later: the budget stays as it is and your change isn't saved, so you can make it again.` | `A backup is made first. If one of your devices can't update yet, choose Later: the budget stays as it is and your change isn't saved, so you can make it again.` |  |  | `UrBudget/Core/EditReview.swift:197` | December (f57441f3) |
| `This changes reconciled entries in an account that asks before they change.` | `This changes reconciled entries in an account that asks before they change.` |  |  | `UrBudget/Core/EditReview.swift:208` | December (f57441f3) |
| `Outgoing side` | `Outgoing side` |  |  | `UrBudget/Core/EditReview.swift:214` | December (f57441f3) |
| `Incoming side` | `Incoming side` |  |  | `UrBudget/Core/EditReview.swift:214` | December (f57441f3) |
| `Before` | `Before` |  |  | `UrBudget/Core/EditReview.swift:219` | December (f57441f3) |
| `After` | `After` |  |  | `UrBudget/Core/EditReview.swift:220` | December (f57441f3) |
| `Cleared balance` | `Cleared balance` |  |  | `UrBudget/Core/EditReview.swift:229` | December (f57441f3) |
| `${show}` | `${show}` |  |  | `UrBudget/Widgets/WidgetIntents.swift (EnvelopesIntent.parameterSummary, through the App Intents metadata)` | older (parameter summary, before 6353eee2) |
| `${show} ${categories}` | `${show} ${categories}` |  |  | `UrBudget/Widgets/WidgetIntents.swift (EnvelopesIntent.parameterSummary, through the App Intents metadata)` | older (parameter summary, before 6353eee2) |
| `${show} ${group}` | `${show} ${group}` |  |  | `UrBudget/Widgets/WidgetIntents.swift (EnvelopesIntent.parameterSummary, through the App Intents metadata)` | older (parameter summary, before 6353eee2) |
| `Time` | `Time` |  |  | `UrBudget/Screens/Budget/GuideLearn.swift:168`, `UrBudget/Screens/Planning/LoanPayoffViews.swift:891` | December (05073cc1) |
| `Weekly on %@ at %@, on this phone.` | `Weekly on %1$@ at %2$@, on this phone.` |  |  | `UrBudget/Screens/Budget/GuideLearn.swift:185` | December (05073cc1) |
| `Next reminder: %@` | `Next reminder: %@` |  |  | `UrBudget/Screens/Budget/GuideLearn.swift:192` | December (05073cc1) |
| `Add as the scheduled transaction due %@` | `Add as the scheduled transaction due %@` |  |  | `UrBudget/Screens/Imports/ImportsSupport.swift:211` | December (914b1ca8) |
| `Add as the scheduled %@ due %@` | `Add as the scheduled %1$@ due %2$@` |  |  | `UrBudget/Screens/Imports/ImportsSupport.swift:212` | December (914b1ca8) |
| `The lender's charge for the installment due %@ · replaces the estimate of %@` | `The lender's charge for the installment due %1$@ · replaces the estimate of %2$@` |  |  | `UrBudget/Screens/Imports/ImportsSupport.swift:222` | December (914b1ca8) |
| `The lender's charge for the installment due %@` | `The lender's charge for the installment due %@` |  |  | `UrBudget/Screens/Imports/ImportsSupport.swift:220` | December (914b1ca8) |
| `Update UrBudget on this device to open this budget. Your other budgets stay available.` | `Update UrBudget on this device to open this budget. Your other budgets stay available.` |  |  | `UrBudget/Screens/Library/LibraryView.swift:268` | December (f57441f3) |
| `Add the loan's details to see when it's paid off.` | `Add the loan's details to see when it's paid off.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:32` | December (4ae420a6) |
| `This loan has no payoff plan.` | `This loan has no payoff plan.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:33` | December (4ae420a6) |
| `This loan's details need repair before anything is worked out from them.` | `This loan's details need repair before anything is worked out from them.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:34` | December (4ae420a6) |
| `This loan was set up in a newer version of UrBudget. Update the app to see its plan.` | `This loan was set up in a newer version of UrBudget. Update the app to see its plan.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:35` | December (4ae420a6) |
| `Check the loan's dates: one of them isn't valid.` | `Check the loan's dates: one of them isn't valid.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:36` | December (4ae420a6) |
| `This payment doesn't cover the interest, so the loan is never paid off.` | `This payment doesn't cover the interest, so the loan is never paid off.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:37` | December (4ae420a6) |
| `No payment pays it off by that date.` | `No payment pays it off by that date.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:38` | December (4ae420a6) |
| `Paid off.` | `Paid off.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:39` | December (4ae420a6) |
| `Some of this loan's history couldn't be read, so these figures may be off.` | `Some of this loan's history couldn't be read, so these figures may be off.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:40` | December (4ae420a6) |
| `The %@ payment came without its interest and fees: about %@.` | `The %1$@ payment came without its interest and fees: about %2$@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:71` | December (4ae420a6) |
| `The %@ installment has its charges recorded more than once.` | `The %@ installment has its charges recorded more than once.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:74` | December (4ae420a6) |
| `An estimated charge for %@ isn't needed any more.` | `An estimated charge for %@ isn't needed any more.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:77` | December (4ae420a6) |
| `More than one payment covers the transfer due %@.` | `More than one payment covers the transfer due %@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:80` | December (4ae420a6) |
| `A payment may be for the next installment, due %@. It counts as extra principal until you choose.` | `A payment may be for the next installment, due %@. It counts as extra principal until you choose.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:89` | December (116af0bc) |
| `The transfer due %@ hasn't been recorded yet.` | `The transfer due %@ hasn't been recorded yet.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:92` | December (4ae420a6) |
| `A charge on this loan doesn't say which month it's for.` | `A charge on this loan doesn't say which month it's for.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:94` | December (4ae420a6) |
| `A scheduled transfer for the installment due %@ came after it, with more than it needed.` | `A scheduled transfer for the installment due %@ came after it, with more than it needed.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:97` | December (116af0bc) |
| `interest` | `interest` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:104` | December (4ae420a6) |
| `fees` | `fees` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:105` | December (4ae420a6) |
| `escrow` | `escrow` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:106` | December (4ae420a6) |
| `installment` | `installment` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:107` | December (116af0bc) |
| `other charges` | `other charges` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:108` | December (116af0bc) |
| `The installment due %@ is paid.` | `The installment due %@ is paid.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:148` | December (4ae420a6) |
| `The installment due %@ is waived.` | `The installment due %@ is waived.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:149` | December (4ae420a6) |
| `Late: %@ was due %@.` | `Late: %1$@ was due %2$@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:151` | December (4ae420a6) |
| `%@ still to pay by %@.` | `%1$@ still to pay by %2$@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:152` | December (4ae420a6) |
| `Next: %@ due %@.` | `Next: %1$@ due %2$@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:153` | December (4ae420a6) |
| `%@ set aside · %@ still needed` | `%1$@ set aside · %2$@ still needed` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:161` | December (4ae420a6) |
| `%@: %@ set aside` | `%1$@: %2$@ set aside` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:168` | December (4ae420a6) |
| `%@: %@ short of %@` | `%1$@: %2$@ short of %3$@` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:171` | December (4ae420a6) |
| `%@: %@, not known yet` | `%1$@: %2$@, not known yet` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:172` | December (4ae420a6) |
| `Waived: %@ of %@ for the installment due %@.` | `Waived: %1$@ of %2$@ for the installment due %3$@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:263` | December (116af0bc) |
| `Restored the %@ for %@.` | `Restored the %1$@ for %2$@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:265` | December (116af0bc) |
| `Waived` | `Waived` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:270` | December (116af0bc) |
| `Which payment is the %@ transfer due %@?` | `Which payment is the %1$@ transfer due %2$@?` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:346` | December (116af0bc) |
| `Add estimate` | `Add estimate` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:306` | December (4ae420a6) |
| `Waive all` | `Waive all` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:319` | December (116af0bc) |
| `Remove estimate` | `Remove estimate` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:323`, `UrBudget/Screens/Planning/LoanPayoffViews.swift:336`, `UrBudget/Screens/Planning/LoanPayoffViews.swift:471` | December (4ae420a6) |
| `Count it toward the installment due %@` | `Count it toward the installment due %@` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:369`, `UrBudget/Screens/Planning/LoanPayoffViews.swift:383` | December (116af0bc) |
| `Count as extra principal` | `Count as extra principal` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:373` | December (4ae420a6) |
| `Keep %@ as extra principal` | `Keep %@ as extra principal` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:380` | December (116af0bc) |
| `Split into a statement…` | `Split into a statement…` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:390` | December (0631d721) |
| `Needs a look` | `Needs a look` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:292` | December (4ae420a6) |
| `Added the estimated charges.` | `Added the estimated charges.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:308` | December (4ae420a6) |
| `Waive the %@ (%@)` | `Waive the %1$@ (%2$@)` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:314` | December (116af0bc) |
| `Waived the %@ for %@.` | `Waived the %1$@ for %2$@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:315` | December (116af0bc) |
| `Waived the charges for %@.` | `Waived the charges for %@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:319` | December (116af0bc) |
| `Removed the estimate.` | `Removed the estimate.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:325`, `UrBudget/Screens/Planning/LoanPayoffViews.swift:336`, `UrBudget/Screens/Planning/LoanPayoffViews.swift:501` | December (4ae420a6) |
| `Estimated %@ of %@ on %@` | `Estimated %1$@ of %2$@ on %3$@` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:333` | December (116af0bc) |
| `Lender's %@ of %@ on %@` | `Lender's %1$@ of %2$@ on %3$@` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:334` | December (116af0bc) |
| `Move to its installment…` | `Move to its installment…` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:339` | December (116af0bc) |
| `%@ on %@` | `%1$@ on %2$@` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:351` | December (116af0bc) |
| `This is the transfer` | `This is the transfer` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:353` | December (116af0bc) |
| `The %@ payment is the scheduled transfer; the other stays a payment.` | `The %@ payment is the scheduled transfer; the other stays a payment.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:354` | December (116af0bc) |
| `Counted it toward the installment due %@.` | `Counted it toward the installment due %@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:371` | December (116af0bc) |
| `Counted it as extra principal.` | `Counted it as extra principal.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:375` | December (4ae420a6) |
| `Kept the %@ as extra principal.` | `Kept the %@ as extra principal.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:380` | December (116af0bc) |
| `Counted the %@ toward the installment due %@.` | `Counted the %1$@ toward the installment due %2$@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:384` | December (116af0bc) |
| `Enter the transfer` | `Enter the transfer` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:396` | December (0631d721) |
| `Skip it: a payment stood in for it` | `Skip it: a payment stood in for it` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:401` | December (0631d721) |
| `Entered the scheduled transfer.` | `Entered the scheduled transfer.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:399` | December (0631d721) |
| `Skipped the scheduled transfer due %@.` | `Skipped the scheduled transfer due %@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:403` | December (0631d721) |
| `Remove the estimate?` | `Remove the estimate?` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:480` | December (116af0bc) |
| `The estimated %@ of %@ for the installment due %@.` | `The estimated %1$@ of %2$@ for the installment due %3$@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:464` | December (116af0bc) |
| `That installment is paid, so removing its estimate waives the %@: the loan won't count it. Undo brings it back.` | `That installment is paid, so removing its estimate waives the %@: the loan won't count it. Undo brings it back.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:466` | December (116af0bc) |
| `Another charge or a waiver already covers it, so it can go as it is.` | `Another charge or a waiver already covers it, so it can go as it is.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:467` | December (116af0bc) |
| `Waive and remove` | `Waive and remove` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:471` | December (116af0bc) |
| `Removed the estimate and waived the %@ for %@.` | `Removed the estimate and waived the %1$@ for %2$@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:500` | December (116af0bc) |
| `Remove the payoff plan?` | `Remove the payoff plan?` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:678` | December (4ae420a6) |
| `Each month` | `Each month` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:593` | December (4ae420a6) |
| `Suggested from the monthly transfer into this loan. Check it against your statement.` | `Suggested from the monthly transfer into this loan. Check it against your statement.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:697` | December (4ae420a6) |
| `Suggested from the day of your last payment. Check it against your statement.` | `Suggested from the day of your last payment. Check it against your statement.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:698` | December (4ae420a6) |
| `Check the first due date against your statement.` | `Check the first due date against your statement.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:699` | December (4ae420a6) |
| `The required payment (%@)` | `The required payment (%@)` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:588` | December (4ae420a6) |
| `More each month` | `More each month` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:589` | December (4ae420a6) |
| `Enough to pay it off by a date` | `Enough to pay it off by a date` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:590` | December (4ae420a6) |
| `Set the money aside in its payment category each month` | `Set the money aside in its payment category each month` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:607` | December (4ae420a6) |
| `Set the money aside in %@ each month` | `Set the money aside in %@ each month` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:606` | December (4ae420a6) |
| `%@ stops setting money aside for this loan.` | `%@ stops setting money aside for this loan.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:707` | December (4ae420a6) |
| `%@'s target becomes the plan for: %@.` | `%1$@'s target becomes the plan for: %2$@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:710` | December (4ae420a6) |
| `It replaces its %@ monthly target.` | `It replaces its %@ monthly target.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:713` | December (4ae420a6) |
| `It replaces its current target.` | `It replaces its current target.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:715` | December (4ae420a6) |
| `Setting money aside` | `Setting money aside` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:620` | December (4ae420a6) |
| `Monthly transfer` | `Monthly transfer` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:629` | December (4ae420a6) |
| `The first transfer is after the first due date: that installment would be late.` | `The first transfer is after the first due date: that installment would be late.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:641` | December (4ae420a6) |
| `Resume transfers` | `Resume transfers` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:645` | December (4ae420a6) |
| `Pause transfers` | `Pause transfers` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:645` | December (4ae420a6) |
| `Choose each time` | `Choose each time` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:624` | December (4ae420a6) |
| `None: I'll record each payment` | `None: I'll record each payment` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:630` | December (4ae420a6) |
| `Add a monthly transfer` | `Add a monthly transfer` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:631` | December (4ae420a6) |
| `The %@ transfer on the %@` | `The %1$@ transfer on the %2$@` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:634` | December (4ae420a6) |
| `First transfer` | `First transfer` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:638` | December (4ae420a6) |
| `Paying it` | `Paying it` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:648` | December (4ae420a6) |
| `The linked transfer is paused.` | `The linked transfer is paused.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:651` | December (4ae420a6) |
| `The linked transfer is on.` | `The linked transfer is on.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:651` | December (4ae420a6) |
| `Paid off %@: %lld payments, the last %@, with %@ of interest.` | `Paid off %1$@: %2$#@payments@, the last %3$@, with %4$@ of interest.`; `payments` (argument 2): one `%arg payment`, other `%arg payments` | yes |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:726` | December (4ae420a6) |
| `That takes %@ a month.` | `That takes %@ a month.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:728` | December (4ae420a6) |
| `Remove plan` | `Remove plan` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:663`, `UrBudget/Screens/Planning/LoanPayoffViews.swift:679` | December (4ae420a6) |
| `Save plan` | `Save plan` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:674` | December (4ae420a6) |
| `Its loan details stay. You can undo this.` | `Its loan details stay. You can undo this.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:681` | December (4ae420a6) |
| `Choose the first due date and the amount.` | `Choose the first due date and the amount.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:787` | December (4ae420a6) |
| `Choose the date of the first transfer.` | `Choose the date of the first transfer.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:789` | December (4ae420a6) |
| `Saved the payoff plan for %@.` | `Saved the payoff plan for %@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:791` | December (4ae420a6) |
| `Review the categories this plan changes first.` | `Review the categories this plan changes first.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:788` | December (4ae420a6) |
| `Removed the payoff plan for %@. Its loan details stay.` | `Removed the payoff plan for %@. Its loan details stay.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:804` | December (4ae420a6) |
| `Resumed the transfers to %@.` | `Resumed the transfers to %@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:815` | December (4ae420a6) |
| `Paused the transfers to %@.` | `Paused the transfers to %@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:818` | December (4ae420a6) |
| `Compare debts` | `Compare debts` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:908`, `UrBudget/Screens/Planning/LoanPlannerView.swift:669`, `UrBudget/Screens/Planning/LoanPlannerView.swift:82` | December (4ae420a6) |
| `Each month for all of them` | `Each month for all of them` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:847` | December (4ae420a6) |
| `Pay extra to` | `Pay extra to` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:852` | December (4ae420a6) |
| `Highest rate first` | `Highest rate first` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:853` | December (4ae420a6) |
| `Smallest balance first` | `Smallest balance first` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:854` | December (4ae420a6) |
| `The minimums together are %@ a month. Enter at least that.` | `The minimums together are %@ a month. Enter at least that.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:930` | December (4ae420a6) |
| `At this amount a debt never goes down: its interest is more than it's paid.` | `At this amount a debt never goes down: its interest is more than it's paid.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:931` | December (4ae420a6) |
| `Paying these off takes more than 100 years at this amount.` | `Paying these off takes more than 100 years at this amount.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:932` | December (4ae420a6) |
| `No debts with loan details to compare.` | `No debts with loan details to compare.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:933` | December (4ae420a6) |
| `%@ a month above the minimums goes to one debt at a time; when one is paid off, its payment moves to the next.` | `%@ a month above the minimums goes to one debt at a time; when one is paid off, its payment moves to the next.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:935` | December (4ae420a6) |
| `Owed %@ · %@ · minimum %@` | `Owed %1$@ · %2$@ · minimum %3$@` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:872` | December (4ae420a6) |
| `Open its plan` | `Open its plan` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:877` | December (4ae420a6) |
| `%lld. %@` | `%1$lld. %2$@` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:865` | December (4ae420a6) |
| `Order` | `Order` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:883` | December (4ae420a6) |
| `All paid off` | `All paid off` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:889` | December (4ae420a6) |
| `No loan details yet` | `No loan details yet` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:941` | December (4ae420a6) |
| `Its details need repair` | `Its details need repair` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:942` | December (4ae420a6) |
| `Set up in a newer version` | `Set up in a newer version` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:943` | December (4ae420a6) |
| `Not included: %@.` | `Not included: %@.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:901` | December (4ae420a6) |
| `Only a comparison: it changes no plan. Open a debt's plan to pay it that way. Every debt is counted monthly from the 1st of next month.` | `Only a comparison: it changes no plan. Open a debt's plan to pay it that way. Every debt is counted monthly from the 1st of next month.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:905` | December (4ae420a6) |
| `Review payment lines` | `Review payment lines` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1093` | December (4ae420a6) |
| `A %@ payment for the installment due %@. It stays that amount and counts for that installment.` | `A %1$@ payment for the installment due %2$@. It stays that amount and counts for that installment.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1019` | December (4ae420a6) |
| `Charge type` | `Charge type` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1026`, `UrBudget/Screens/Planning/LoanPlannerView.swift:1220` | December (4ae420a6) |
| `Other charges` | `Other charges` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1030`, `UrBudget/Screens/Planning/LoanPayoffViews.swift:1178` | December (4ae420a6) |
| `The payment's category` | `The payment's category` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1037` | December (4ae420a6) |
| `Remove line` | `Remove line` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1043` | December (4ae420a6) |
| `Add a line` | `Add a line` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1047` | December (4ae420a6) |
| `Interest and fees paid with it` | `Interest and fees paid with it` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1050` | December (4ae420a6) |
| `%@ estimated on %@` | `%1$@ estimated on %2$@` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1062`, `UrBudget/Screens/Planning/LoanPayoffViews.swift:1238` | December (4ae420a6) |
| `Estimated charges these lines replace` | `Estimated charges these lines replace` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1066`, `UrBudget/Screens/Planning/LoanPayoffViews.swift:1241` | December (4ae420a6) |
| `Its %lld cost lines (%@) become one charge on the loan, kept as the statement's record; the payment becomes one transfer.` | `Its %1$#@lines@ (%2$@) become one charge on the loan, kept as the statement's record; the payment becomes one transfer.`; `lines` (argument 1): one `%arg cost line`, other `%arg cost lines` | yes |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1073` | December (4ae420a6) |
| `Owed now: %@; after this change: %@` | `Owed now: %1$@; after this change: %2$@` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1080`, `UrBudget/Screens/Planning/LoanPayoffViews.swift:1246` | December (4ae420a6) |
| `%lld estimated charges are removed.` | one `%lld estimated charge is removed.`; other `%lld estimated charges are removed.` | yes |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1081` | December (4ae420a6) |
| `What changes` | `What changes` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1083`, `UrBudget/Screens/Planning/LoanPayoffViews.swift:1248` | December (4ae420a6) |
| `Split the interest and fees out of the payment.` | `Split the interest and fees out of the payment.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1149` | December (4ae420a6) |
| `Combined the payment's lines into one transfer.` | `Combined the payment's lines into one transfer.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1150` | December (4ae420a6) |
| `Charge category` | `Charge category` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1104` | December (4ae420a6) |
| `Split the lender's charge` | `Split the lender's charge` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1257` | December (0631d721) |
| `A %@ charge on %@. Choose the installment it's the statement of and what it's made of.` | `A %1$@ charge on %2$@. Choose the installment it's the statement of and what it's made of.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1208` | December (0631d721) |
| `Installment` | `Installment` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1210` | December (0631d721) |
| `The parts add up to %@ of the %@ charge.` | `The parts add up to %1$@ of the %2$@ charge.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1224` | December (0631d721) |
| `Saved the lender's charge as the %@ statement.` | `Saved the lender's charge as the %@ statement.` |  |  | `UrBudget/Screens/Planning/LoanPayoffViews.swift:1290` | December (0631d721) |
| `Unsaved changes. The plan and the planner below use the saved details until you save.` | `Unsaved changes. The plan and the planner below use the saved details until you save.` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:555` | December (4ae420a6) |
| `%@ more was paid than owed: a credit on this loan.` | `%@ more was paid than owed: a credit on this loan.` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:629`, `UrBudget/Screens/Transactions/TransactionsList.swift:1705` | December (4ae420a6) |
| `Confirm %@ is paid off?` | `Confirm %@ is paid off?` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:638` | December (4ae420a6) |
| `Confirm paid off` | `Confirm paid off` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:637`, `UrBudget/Screens/Planning/LoanPlannerView.swift:639` | December (4ae420a6) |
| `Its monthly transfer is paused. You can undo this.` | `Its monthly transfer is paused. You can undo this.` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:641` | December (4ae420a6) |
| `No payoff plan yet: these figures use the loan's details from next month.` | `No payoff plan yet: these figures use the loan's details from next month.` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:659` | December (4ae420a6) |
| `Your plan: %@ a month, due on the %@ from %@.` | `Your plan: %1$@ a month, due on the %2$@ from %3$@.` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:656` | December (4ae420a6) |
| `Confirmed %@ is paid off.` | `Confirmed %@ is paid off.` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:679` | December (4ae420a6) |
| `Set up a plan like this` | `Set up a plan like this` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:803` | December (4ae420a6) |
| `Use as my plan` | `Use as my plan` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:803` | December (4ae420a6) |
| `What if` | `What if` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:807` | December (116af0bc) |
| `The category is for this payment only; the plan keeps its own.` | `The category is for this payment only; the plan keeps its own.` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:1267` | December (4ae420a6) |
| `A payment dated ahead goes to the next installment. What it counts toward, and its interest and fees, are chosen once it's paid.` | `A payment dated ahead goes to the next installment. What it counts toward, and its interest and fees, are chosen once it's paid.` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:1204` | December (4ae420a6) |
| `%@ extra principal` | `%@ extra principal` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:1236` | December (4ae420a6) |
| `Owed after: %@` | `Owed after: %@` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:1238` | December (4ae420a6) |
| `Counts toward` | `Counts toward` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:1207` | December (4ae420a6) |
| `Of which interest and fees` | `Of which interest and fees` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:1215` | December (4ae420a6) |
| `The next installment, due %@` | `The next installment, due %@` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:1209` | December (116af0bc) |
| `The next installment due` | `The next installment due` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:1211` | December (4ae420a6) |
| `Extra principal only` | `Extra principal only` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:1213` | December (4ae420a6) |
| `%@ for the installment due %@, %@ extra` | `%1$@ for the installment due %2$@, %3$@ extra` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:1232` | December (4ae420a6) |
| `%@ for the installment due %@` | `%1$@ for the installment due %2$@` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:1233` | December (4ae420a6) |
| `Where this payment goes` | `Where this payment goes` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:1245` | December (4ae420a6) |
| `The %@ of interest and fees is its own line, spending the category; the rest goes to the loan.` | `The %@ of interest and fees is its own line, spending the category; the rest goes to the loan.` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:1248` | December (4ae420a6) |
| `Enter interest and fees as less than the payment.` | `Enter interest and fees as less than the payment.` |  |  | `UrBudget/Screens/Planning/LoanPlannerView.swift:1319` | December (4ae420a6) |
| `Default subcategory` | `Default subcategory` |  |  | `UrBudget/Screens/Planning/PayeesView.swift:324` | December (88cb1b8b) |
| `No subcategory` | `No subcategory` |  |  | `UrBudget/Screens/Planning/PayeesView.swift:892`, `UrBudget/Screens/Reports/ReportModels.swift:3080`, `UrBudget/Screens/Reports/ReportModels.swift:3097`, `UrBudget/Screens/Transactions/TransactionsList.swift:475` | December (88cb1b8b) |
| `Deleted subcategory` | `Deleted subcategory` |  |  | `UrBudget/Screens/Planning/PayeesView.swift:894` | December (88cb1b8b) |
| `Needs updating: its subcategory no longer exists, so %@ alone is filled in.` | `Needs updating: its subcategory no longer exists, so %@ alone is filled in.` |  |  | `UrBudget/Screens/Planning/PayeesView.swift:902` | December (88cb1b8b) |
| `Needs updating: %@ can't be chosen any more, so %@ alone is filled in.` | `Needs updating: %1$@ can't be chosen any more, so %2$@ alone is filled in.` |  |  | `UrBudget/Screens/Planning/PayeesView.swift:900` | December (88cb1b8b) |
| `%lld subcategories` | one `%lld subcategory`; other `%lld subcategories` | yes |  | `UrBudget/UI/Pickers.swift:193` | December (c64c0b6e) |
| `Hide subcategories of %@` | `Hide subcategories of %@` |  |  | `UrBudget/UI/Pickers.swift:203` | December (c64c0b6e) |
| `Show subcategories of %@` | `Show subcategories of %@` |  |  | `UrBudget/UI/Pickers.swift:203` | December (c64c0b6e) |
| `Available in %@` | `Available in %@` |  |  | `UrBudget/UI/Pickers.swift:245` | December (81ed6991) |
| `Confirm and record` | `Confirm and record` |  |  | `UrBudget/Screens/Transactions/ReimburseSheet.swift:181` | December (88cb1b8b) |
| `Less detail` | `Less detail` |  |  | `UrBudget/Screens/Transactions/ReimburseSheet.swift:480` | December (88cb1b8b) |
| `This deposit can only take 100 lines, so each category's share goes on one line without its subcategories.` | `This deposit can only take 100 lines, so each category's share goes on one line without its subcategories.` |  |  | `UrBudget/Screens/Transactions/ReimburseSheet.swift:482` | December (88cb1b8b) |
| `The expense or the deposit changed since you checked. Check what will be recorded and confirm again.` | `The expense or the deposit changed since you checked. Check what will be recorded and confirm again.` |  |  | `UrBudget/Screens/Transactions/ReimburseSheet.swift:529` | December (88cb1b8b) |
| `Opens the loan's register` | `Opens the loan's register` |  |  | `UrBudget/Screens/Reports/ReportBodies.swift:1158` | December (4ae420a6) |
| `Due now` | `Due now` |  |  | `UrBudget/Screens/Reports/ReportBodies.swift:1667` | December (dc632e6e) |
| `Not entered yet` | `Not entered yet` |  |  | `UrBudget/Screens/Reports/ReportBodies.swift:1667` | December (dc632e6e) |
| `A planned loan couldn't be projected, so its payments are missing here.` | `A planned loan couldn't be projected, so its payments are missing here.` |  |  | `UrBudget/Screens/Reports/ReportBodies.swift:1669` | December (dc632e6e) |
| `Opens the loan's payoff plan` | `Opens the loan's payoff plan` |  |  | `UrBudget/Screens/Reports/ReportBodies.swift:1690` | December (116af0bc) |
| `planned loan payment` | `planned loan payment` |  |  | `UrBudget/Screens/Reports/ReportModels.swift:2946` | December (dc632e6e) |
| `%lld due since %@` | `%1$#@due@ since %2$@`; `due` (argument 1): one `%arg due`, other `%arg due` | yes |  | `UrBudget/Screens/Reports/ReportModels.swift:2995` | December (dc632e6e) |
| `due %@` | `due %@` |  |  | `UrBudget/Screens/Reports/ReportModels.swift:2995` | December (dc632e6e) |
| `Counted on %@` | `Counted on %@` |  |  | `UrBudget/Screens/Reports/ReportModels.swift:2966` | December (dc632e6e) |
| `Not counted until it's entered` | `Not counted until it's entered` |  |  | `UrBudget/Screens/Reports/ReportModels.swift:2967` | December (dc632e6e) |
| `Not counted: the forecast ends today` | `Not counted: the forecast ends today` |  |  | `UrBudget/Screens/Reports/ReportModels.swift:2967` | December (dc632e6e) |
| `Update “%@”` | `Update “%@”` |  |  | `UrBudget/Screens/Transactions/SavedViewsMenu.swift:65` | December (eb554c8c) |
| `Rename “%@”…` | `Rename “%@”…` |  |  | `UrBudget/Screens/Transactions/SavedViewsMenu.swift:70` | December (eb554c8c) |
| `Delete “%@”` | `Delete “%@”` |  |  | `UrBudget/Screens/Transactions/SavedViewsMenu.swift:72` | December (eb554c8c) |
| `Save view…` | `Save view…` |  |  | `UrBudget/Screens/Transactions/SavedViewsMenu.swift:62` | December (eb554c8c) |
| `Delete the view “%@”?` | `Delete the view “%@”?` |  |  | `UrBudget/Screens/Transactions/SavedViewsMenu.swift:114` | December (eb554c8c) |
| `Repair “%@”` | `Repair “%@”` |  |  | `UrBudget/Screens/Transactions/SavedViewsMenu.swift:121` | December (eb554c8c) |
| `Rename view` | `Rename view` |  |  | `UrBudget/Screens/Transactions/SavedViewsMenu.swift:107` | December (eb554c8c) |
| `Save view` | `Save view` |  |  | `UrBudget/Screens/Transactions/SavedViewsMenu.swift:107` | December (eb554c8c) |
| `View name` | `View name` |  |  | `UrBudget/Screens/Transactions/SavedViewsMenu.swift:109` | December (eb554c8c) |
| `Rename` | `Rename` |  |  | `UrBudget/Screens/Transactions/SavedViewsMenu.swift:111` | December (eb554c8c) |
| `Only the view goes. The budget and its transactions stay as they are.` | `Only the view goes. The budget and its transactions stay as they are.` |  |  | `UrBudget/Screens/Transactions/SavedViewsMenu.swift:119` | December (eb554c8c) |
| `Remove them and open` | `Remove them and open` |  |  | `UrBudget/Screens/Transactions/SavedViewsMenu.swift:124` | December (eb554c8c) |
| `Delete view` | `Delete view` |  |  | `UrBudget/Screens/Transactions/SavedViewsMenu.swift:126` | December (eb554c8c) |
| `Opening it without them would list more transactions than the view did.` | `Opening it without them would list more transactions than the view did.` |  |  | `UrBudget/Screens/Transactions/SavedViewsMenu.swift:129` | December (eb554c8c) |
| `An account it uses was deleted or merged.` | `An account it uses was deleted or merged.` |  |  | `UrBudget/Screens/Transactions/SavedViewsMenu.swift:135` | December (eb554c8c) |
| `A category it uses was deleted or merged.` | `A category it uses was deleted or merged.` |  |  | `UrBudget/Screens/Transactions/SavedViewsMenu.swift:136` | December (eb554c8c) |
| `A subcategory it uses is gone.` | `A subcategory it uses is gone.` |  |  | `UrBudget/Screens/Transactions/SavedViewsMenu.swift:137` | December (eb554c8c) |
| `It has a filter this version of UrBudget can’t use.` | `It has a filter this version of UrBudget can’t use.` |  |  | `UrBudget/Screens/Transactions/SavedViewsMenu.swift:138` | December (eb554c8c) |
| `Hide amounts in the app` | `Hide amounts in the app` |  |  | `UrBudget/Screens/Library/SettingsView.swift:334` | December (5601d8c9) |
| `Shows ••• in place of amounts on this device, for sharing your screen or using the app in public. Use the eye beside a hidden amount to see it for a moment. Text you type yourself, such as memos, names and messages to the assistant, can still show amounts, and exports and shared files keep the real figures. The widgets have their own setting.` | `Shows ••• in place of amounts on this device, for sharing your screen or using the app in public. Use the eye beside a hidden amount to see it for a moment. Text you type yourself, such as memos, names and messages to the assistant, can still show amounts, and exports and shared files keep the real figures. The widgets have their own setting.` |  |  | `UrBudget/Screens/Library/SettingsView.swift:335` | December (5601d8c9) |
| `Rename subcategory` | `Rename subcategory` |  |  | `UrBudget/Screens/Budget/SubcategoriesView.swift:107` | December (c64c0b6e) |
| `Rename %@` | `Rename %@` |  |  | `UrBudget/Screens/Budget/SubcategoriesView.swift:63` | December (c64c0b6e) |
| `Archive %@` | `Archive %@` |  |  | `UrBudget/Screens/Budget/SubcategoriesView.swift:66` | December (c64c0b6e) |
| `Archived %@.` | `Archived %@.` |  |  | `UrBudget/Screens/Budget/SubcategoriesView.swift:134` | December (c64c0b6e) |
| `Restored %@.` | `Restored %@.` |  |  | `UrBudget/Screens/Budget/SubcategoriesView.swift:134` | December (c64c0b6e) |
| `New subcategory` | `New subcategory` |  |  | `UrBudget/Screens/Budget/SubcategoriesView.swift:70` | December (c64c0b6e) |
| `Added %@ to %@.` | `Added %1$@ to %2$@.` |  |  | `UrBudget/Screens/Budget/SubcategoriesView.swift:126` | December (c64c0b6e) |
| `Every subcategory spends from %@: its money, target and Available stay the category’s.` | `Every subcategory spends from %@: its money, target and Available stay the category’s.` |  |  | `UrBudget/Screens/Budget/SubcategoriesView.swift:77` | December (c64c0b6e) |
| `Restore %@` | `Restore %@` |  |  | `UrBudget/Screens/Budget/SubcategoriesView.swift:94` | December (c64c0b6e) |
| `%lld archived` | one `%lld archived`; other `%lld archived` | yes |  | `UrBudget/Screens/Budget/SubcategoriesView.swift:98` | December (c64c0b6e) |
| `Renamed to %@.` | `Renamed to %@.` |  |  | `UrBudget/Screens/Budget/SubcategoriesView.swift:115` | December (c64c0b6e) |
| `%@ › %@` | `%1$@ › %2$@` |  | A line's category with its subcategory: "Food & Drinks › Coffee". Each name arrives already isolated for right-to-left text. | `UrBudget/Core/SubcategoryPath.swift:13` | December (ae1d2d70) |
| `Subcategory unavailable` | `Subcategory unavailable` |  |  | `UrBudget/Screens/Transactions/TransactionEditor.swift:338` | December (c64c0b6e) |
| `Review payment lines…` | `Review payment lines…` |  |  | `UrBudget/Screens/Transactions/TransactionsList.swift:992` | December (4ae420a6) |
| `Needs a look: open Loan details & payoff.` | `Needs a look: open Loan details & payoff.` |  |  | `UrBudget/Screens/Transactions/TransactionsList.swift:1708` | December (4ae420a6) |
| `Change hidden while amounts are hidden` | `Change hidden while amounts are hidden` |  |  | `UrBudget/Screens/Budget/UnassignedSheet.swift:192` | December (5601d8c9) |
| `Assigns what each category still needs for its %@ target, and moves money to what's overspent. Overspent categories go first, then the targets due soonest.` | `Assigns what each category still needs for its %@ target, and moves money to what's overspent. Overspent categories go first, then the targets due soonest.` |  |  | `UrBudget/Screens/Budget/UnassignedSheet.swift:602` | December (9cb2209d) |
| `Only use available money` | `Only use available money` |  |  | `UrBudget/Screens/Budget/UnassignedSheet.swift:483` | December (9cb2209d) |
| `Remember for this budget` | `Remember for this budget` |  |  | `UrBudget/Screens/Budget/UnassignedSheet.swift:484` | December (9cb2209d) |
| `Reset` | `Reset` |  |  | `UrBudget/Screens/Budget/UnassignedSheet.swift:486` | December (9cb2209d) |
| `It assigns no more than Unassigned can spare; the rest stays needed.` | `It assigns no more than Unassigned can spare; the rest stays needed.` |  |  | `UrBudget/Screens/Budget/UnassignedSheet.swift:493` | December (9cb2209d) |
| `It assigns everything still needed, even beyond what Unassigned holds.` | `It assigns everything still needed, even beyond what Unassigned holds.` |  |  | `UrBudget/Screens/Budget/UnassignedSheet.swift:494` | December (9cb2209d) |
| `Still needed` | `Still needed` |  |  | `UrBudget/Screens/Budget/UnassignedSheet.swift:501` | December (9cb2209d) |
| `Needed now %@` | `Needed now %@` |  |  | `UrBudget/Screens/Budget/UnassignedSheet.swift:502` | December (9cb2209d) |
| `%@ of Unassigned is held for what later months already have assigned, so %@ can be assigned safely now.` | `%1$@ of Unassigned is held for what later months already have assigned, so %2$@ can be assigned safely now.` |  |  | `UrBudget/Screens/Budget/UnassignedSheet.swift:506` | December (9cb2209d) |
| `%@ was due %@` | `%1$@ was due %2$@` |  |  | `UrBudget/Widgets/WidgetModel.swift:576` | December (c1590d45) |
| `%lld more bills short` | one `%lld more bill short`; other `%lld more bills short` | yes |  | `UrBudget/Widgets/WidgetModel.swift:622` | December (c1590d45) |
| `Due in the next %lld days.` | one `Due in the next %lld day.`; other `Due in the next %lld days.` | yes |  | `UrBudget/Widgets/WidgetModel.swift:624` | December (c1590d45) |
| `See bills` | `See bills` |  |  | `UrBudget/Widgets/WidgetModel.swift:625` | December (c1590d45) |
| `Overdue · %@` | `Overdue · %@` |  |  | `UrBudget/Widgets/WidgetMore.swift:289` | December (c1590d45) |
| `A scheduled bill due in the next %lld days whose category doesn't have enough yet` | one `A scheduled bill due in the next %lld day whose category doesn't have enough yet`; other `A scheduled bill due in the next %lld days whose category doesn't have enough yet` | yes |  | `UrBudget/Widgets/WidgetSettingsView.swift:31` | December (c1590d45) |
| `Due within` | `Due within` |  |  | `UrBudget/Widgets/WidgetSettingsView.swift:91`, `UrBudget/Widgets/WidgetSettingsView.swift:93` | December (c1590d45) |
| `%lld more` | one `%lld more`; other `%lld more` | yes |  | `UrBudget/Widgets/WidgetViews.swift:761` | December (c1590d45) |
| `Nothing overspent, and bills due in the next %lld days have what they need.` | one `Nothing overspent, and bills due in the next %lld day have what they need.`; other `Nothing overspent, and bills due in the next %lld days have what they need.` | yes |  | `UrBudget/Widgets/WidgetViews.swift:967` | December (c1590d45) |

## Keys added: InfoPlist (1)

| Key | English | Comment | Source | New in |
| --- | --- | --- | --- | --- |
| `CFBundleName` | `UrBudget` (`$(PRODUCT_NAME)`) | `Bundle name` (Xcode's) | `ios/UrBudget/Info.plist` | older (the Info.plist key predates December) |

Written as Xcode writes it, `extractionState` `extracted_with_value` included. The Home Screen
shows `CFBundleDisplayName`, so this name rarely shows; translators keep `UrBudget`.

The widget extension's Info.plist (`CFBundleDisplayName` `UrBudget`, `CFBundleName`
`UrBudgetWidgets`) has no catalog: the export lists it under a table no target compiles. Not
added: it would need a new catalog in the widget target, and the name is the brand.

## Stale entries (kept)

Nothing was deleted. 87 Localizable entries are in no `.stringsdata` file and nowhere in the
Swift code as a localized string (searched as literals, with interpolations for their
arguments, and for keys built at run time: there are none, `String(localized: key, …)` only
passes literals through). Two appear in the code as engine status values, not catalog keys.

- `%@ months of spending`
- `%lld of %lld days with spending. The Biggest days list opens each day's transactions.`
- `%lld of %lld done`
- `A budget to try things in, with tasks that check themselves.`
- `A scheduled bill due this week whose category doesn't have enough yet`
- `Account balance`
- `Add a category or group`
- `Add an account`
- `Add budget context`
- `Add each bank account and credit card with today's balance. That balance is the money you have to budget.`
- `Add selected budgets to sync`
- `Add transactions as you spend, or import the statement file your bank lets you download (CSV, Excel, OFX, QIF and more) from an account's page. Each one comes out of its category.`
- `Add your accounts`
- `All others`
- `Assign your money`
- `Attach statement, document, or image`
- `Available online`: LibraryView.swift matches it as an engine status value (`case "Available online", "Download removed"`) and shows "Available to download"; not looked up in the catalog
- `Balance over time`
- `Bills due in the next two weeks, and whether their money is there.`
- `Bring in transactions`
- `Cost unavailable`
- `Create a budget or open one from your account library.`
- `Delete local budget`
- `Each has its own history, bank links, assistant chats and backups. Tap the open budget for its name, currency and formats. Swipe another to delete it.`
- `Enter what you owe, with or without a minus sign.`
- `Getting started`
- `Give all of it a job: tap a category's Assigned amount and type on the keypad until Unassigned reaches zero. Quick assign, in the Unassigned sheet, can fill in targets for you.`
- `Hide getting started`
- `Includes %@ in net refunds.`
- `Income breakdown`
- `Income reports`
- `Income vs. expense`
- `Income vs. spending`
- `Its file is missing. Swipe to delete it.`
- `Money in and out`
- `More assistant actions`
- `Move this budget to Trash on all devices? You can restore it from Trash.`
- `Move this local budget to Trash? You can restore it later.`
- `New account`
- `New reply`
- `No assets.`
- `No unfinished edits.`
- `Not done`
- `Nothing overspent, and this week's bills have what they need.`
- `Nothing owed.`
- `Nothing spent yet this month.`
- `Opens this budget`
- `Other refund categories`
- `Payoff dates and extra payments`
- `Payoff planner`
- `Pick something that doesn't come every month, like car insurance or gifts, and give it a target. UrBudget works out what to set aside each month so it's ready when it's due.`
- `Plan for a bigger bill`
- `Planning`
- `Puts this question in the message field`
- `Reconcile %@`
- `Record your spending`
- `Recover as a copy`
- `Recovered local changes`
- `reports.section.statement`
- `Saved on this device`: LibraryView.swift matches it as an engine status value and shows "Saved on device"; not looked up in the catalog
- `Set a target`
- `Shows the budget's name, currency and formats`
- `Spending breakdown`
- `Spending by payee`
- `Spending calendar`
- `Spending over time`
- `Spending reports`
- `Sundays at 6 pm, on this phone.`
- `The bar shows categories with net spending.`
- `The budget and its files are removed from this device. Export a backup first if you want to keep them. Cloud copies are managed separately under Account & sync.`
- `The cards cover the six months ending here.`
- `The method in five cards, about a minute.`
- `These fields were saved before the editor closed. Review them and re-enter the changes you want to keep.`
- `Thinking`
- `This command did not return an editable budget.`
- `To approve`
- `Top categories`
- `Unsaved changes. The planner below already tries them; Save keeps them.`
- `Updating reports`
- `View rows`
- `Wealth`
- `Wealth reports`
- `What you owe`
- `What you own`
- `When a category's Available turns red, tap it and move money over from a category that has some left. Changing the plan is part of the plan.`
- `You're set up. Keep giving every part of your money a job as it comes in.`
- `Your library is empty.`

Xcode 27 also marks three other entries stale that the app does use:

- InfoPlist `Bank statement` and `Budget backup or YNAB export`: the `CFBundleTypeName` of the
  two document types in `Info.plist`, which iOS looks up in `InfoPlist.strings`.
- AppShortcuts `New ${applicationName} transaction`: the shortcut's second phrase
  (`AppActions.swift`). Xcode 27 now writes all phrases as a `stringSet` under the first
  phrase's key; the catalog keeps one entry per phrase, which `LocalizationTests` reads.

## English to look at

Noticed while adding the keys; not changed (the final English pass decides):

- `Its %lld cost lines (%@) become one charge on the loan, …`: with one line the verb stays
  "become" ("Its 1 cost line ($5.00) become one charge"); the plural covers the noun only,
  because the amount sits between them.
- Existing plural entries whose English one form repeats the plural: `%lld of %lld payees`
  ("1 of 1 payees"), `Applied %lld of %lld fixes.` ("Applied 1 of 1 fixes."), `Possible refund ·
  %lld purchases from %@ match` ("1 purchases … match").
- `%lld budget, %lld credit, %lld tracking`: adjectives with no noun ("4 budget, 1 credit").
- Possessives on names the person typed: `Uses %@'s subcategory %@.`, `Restores %@'s archived
  subcategory %@.`, `Replace %@'s own target with the loan's`, `%@'s target becomes the plan
  for: %@.`, `… stay %@'s own.` ("Bills's", and hard to translate).
- Loose words placed into sentences: `interest`, `fees`, `escrow`, `installment`, `other
  charges` fill `The %@ payment came without its interest and fees…`, `Waive the %@ (%@)`,
  `Waived the %@ for %@.` and others; many languages need case or gender agreement a
  translated fragment can't give.
- Curly apostrophes in `It has a filter this version of UrBudget can’t use.` and `… stay the
  category’s.`, where the other added keys use straight ones.
- "Forecast" capitalized as the report's name in most keys but not in `Not counted: the
  forecast ends today`.
- Wording: `A %@ charge on %@. Choose the installment it's the statement of and what it's made
  of.`, `Of which interest and fees`, `Enter interest and fees as less than the payment.`,
  `At this amount a debt never goes down: its interest is more than it's paid.`
- `The lender's charge for the installment due %@ · replaces the estimate of %@`: a clause after
  the middle dot.
- `Undoing this change will not undo the format update.`: "will not" where the app's other text
  contracts.

## Catalog format

The three catalogs are not in Xcode's own layout: they use `": "` separators and keep keys in
the order they were added, as `JSON.stringify(…, null, 2)` writes them (with one exception, the
key `"0"`, which JavaScript would move to the top). Xcode, `xcstringstool sync` and Export
Localizations write ` : ` and sort the keys, so any of them rewrites all 268,000 lines of
`Localizable.xcstrings`; the export did here, and those rewrites were discarded. The additions
keep the file's own layout: one block of new keys in Xcode's sorted order, inserted before the
last entry (`%lld loans`) so a branch appending at the end merges cleanly, and plural English
inserted between `de` and `es` in existing entries, where the catalog's other English sits.
Against `f3d5078b` the catalogs only gain lines (1,492, none removed).
