# iOS integer formats with no catalog entry or no plural forms

Found by the visual-observations fixer on 17 December 2026 (branch `worktree-agent-a6cb3c4cf31681449`, base `e7747d75`), comparing the compiler-extracted strings of a Debug build with `ios/UrBudget/Localizable.xcstrings`. Integer formats only: a full comparison of every extracted key is the iOS extraction task (tracker I-ios-catalog).

- `no entry`: the key is not in the catalog, so English shows in every language and `check-translations.mjs` cannot see it.
- `no plural`: in the catalog with one English form; some count things and need plural variants, some are labels or positions and need none.

| Gap | Table | Key | Where |
| --- | --- | --- | --- |
| no plural | Localizable | `'%lld'` | AccountsView.swift, MoreView.swift |
| no plural | Localizable | `'%lld / %lld'` | AssistantMarkdown.swift |
| no plural | Localizable | `'%lld / 4,000'` | AssistantReport.swift |
| no plural | Localizable | `'%lld already imported'` | BankReview.swift |
| no entry | Localizable | `'%lld archived'` | SubcategoriesView.swift |
| no plural | Localizable | `'%lld budget, %lld credit, %lld tracking'` | YnabImportView.swift |
| no entry | Localizable | `'%lld due since %@'` | ReportModels.swift |
| no entry | Localizable | `'%lld estimated charges are removed.'` | LoanPayoffViews.swift |
| no entry | Localizable | `'%lld lines get the subcategory.'` | CategorySheet.swift |
| no entry | Localizable | `"%lld lines get the subcategory; %lld can't have one and stay %@'s own."` | CategorySheet.swift |
| no entry | Localizable | `'%lld more'` | WidgetViews.swift |
| no entry | Localizable | `'%lld more bills short'` | WidgetModel.swift |
| no plural | Localizable | `'%lld of %lld'` | GuideJourney.swift, GuideLesson.swift, GuideOnBudget.swift, ReportModels.swift |
| no plural | Localizable | `'%lld of %lld requests used today'` | BankConnectionsView.swift |
| no plural | Localizable | `'%lld of %lld tasks done'` | GuideLearn.swift |
| no entry | Localizable | `'%lld payee defaults'` | CategorySheet.swift |
| no plural | Localizable | `'%lld renamed by your payee rules'` | BankReview.swift |
| no plural | Localizable | `'%lld selected'` | ArrangeCategories.swift, TransactionsList.swift |
| no entry | Localizable | `'%lld subcategories'` | Pickers.swift |
| no plural | Localizable | `'%lld · %lld paused'` | SchedulesView.swift |
| no entry | Localizable | `'%lld. %@'` | LoanPayoffViews.swift |
| no entry | Localizable | `"A scheduled bill due in the next %lld days whose category doesn't have enough yet"` | WidgetSettingsView.swift |
| no plural | Localizable | `'Apply %lld of %lld'` | AssistantProposalCard.swift |
| no plural | Localizable | `'Apply %lld of %lld to the import'` | AssistantProposalCard.swift |
| no plural | Localizable | `'Average %@ · Share %@ · Months %lld'` | ReportModels.swift |
| no plural | Localizable | `'Categorize %lld'` | TransactionsList.swift |
| no plural | Localizable | `'Categorize these 200 of the %lld new transactions in %@.'` | AssistantPresentation.swift |
| no plural | Localizable | `"Checked %lld category months against YNAB's plan: every amount matches."` | YnabImportView.swift |
| no plural | Localizable | `'Done (%lld)'` | AssistantHistory.swift |
| no entry | Localizable | `'Due in the next %lld days.'` | WidgetModel.swift |
| no plural | Localizable | `'Enter all %lld due'` | SchedulesView.swift |
| no plural | Localizable | `'Entered the %lld schedules that were due.'` | SchedulesView.swift |
| no plural | Localizable | `'Fixes applied: %lld of %lld. Not applied: %@'` | AssistantPresentation.swift |
| no plural | Localizable | `'Import %lld'` | AssistantImportReview.swift, BankConnectionsView.swift, BankFileImportView.swift, InvestmentsView.swift |
| no plural | Localizable | `'Import rules (%lld)'` | PayeesView.swift |
| no entry | Localizable | `"Its %lld cost lines (%@) become one charge on the loan, kept as the statement's record; the payment becomes one transfer."` | LoanPayoffViews.swift |
| no entry | Localizable | `'Nothing overspent, and bills due in the next %lld days have what they need.'` | WidgetViews.swift |
| no plural | Localizable | `'Only the first 200 of %lld selected transactions are attached.'` | AssistantView.swift |
| no plural | Localizable | `'Page %lld of %lld'` | AssistantMarkdown.swift |
| no entry | Localizable | `'Paid off %@: %lld payments, the last %@, with %@ of interest.'` | LoanPayoffViews.swift |
| no plural | Localizable | `'Payees (%lld)'` | PayeesView.swift |
| no plural | Localizable | `'Photo %lld'` | AssistantPresentation.swift |
| no plural | Localizable | `'Q%lld %@'` | ReportMath.swift |
| no plural | Localizable | `'Remove split line %lld'` | ScheduleEditor.swift, TransactionEditor.swift |
| no plural | Localizable | `'Scheduled · %lld'` | TransactionsList.swift |
| no plural | Localizable | `'Show all %lld'` | CategorySheet.swift, ReportBodies.swift, UnassignedSheet.swift |
| no plural | Localizable | `'Split %lld'` | BankReview.swift |
| no plural | Localizable | `'Split (%lld)'` | PayeesView.swift |
| no plural | Localizable | `'Target %lld%% funded'` | BudgetView.swift, CategorySheet.swift, Components.swift |
| no plural | Localizable | `'Task %lld of %lld'` | GuidePractice.swift |
| no plural | Localizable | `'Through %@ · %lld of %lld requests today'` | BankConnectionsView.swift |
