import Foundation

/// Where an iOS search result opens (Search UrBudget, Request 57; contract section 4, "Route test
/// on each client"). Every registry key whose platforms include iOS has a handler here, with this
/// app's own visible title; `SearchRoutesTests` reads shared/fixtures/search-destinations.json and
/// fails on any key without one. A handler never runs an action: actions open a reviewable form or
/// picker, and existing confirmations and editor guards apply.
enum SearchTarget: Hashable, Sendable {
    /// A tab's own first page.
    case tab(AppTab)
    /// Budget on a month (`month`), with something of it opened (`BudgetOpening`).
    case budget(BudgetOpening)
    /// A register, pushed: an account's, a filter's, a saved view's, an exact receipt, a temporary query.
    case register(RegisterOpening)
    /// A report by its view id (`ReportInfo.id`), with the destination's period.
    case report(String)
    /// A page of More (or one of its pages' sections), pushed, with a scroll anchor.
    case page(SearchPage, anchor: String?)
    /// Learn, on an item (`learnKind`, `learnId`) or one of its sections.
    case learn(LearnOpening)
    /// A form or picker to review: never run.
    case form(SearchForm)
    /// A page's own help (`help.contextual`).
    case help
}

/// What Budget opens for a destination.
enum BudgetOpening: String, Hashable, Sendable {
    case month, unassigned, moves, moveMoney, undo, redo, quickAssign, reduceOverfunding, onlyAvailable, snooze, newGroup,
         newCategory, subcategories, forecastTreatment, category, group, explain, target, categoryNote, overspent, underfunded,
         checkin, attention
}

/// Which register a destination opens.
enum RegisterOpening: String, Hashable, Sendable {
    /// `accounts.register`: the account's register.
    case account
    /// `transactions.focus`: one receipt, scrolled to, highlighted, its lines expanded. Never selected.
    case focus
    /// `transactions.query`: a temporary view; ids, when present, are the whole membership.
    case query
    case needsCategory, unapproved, flagged, splits, inflow, outflow, transfers
    case savedView, savedViewRepair
    /// `payees.history`: the exact payee's receipts.
    case payee
    /// `budget.categoryActivity`: a category's (or a child's) lines in a period.
    case categoryActivity
}

/// A page of More (and the Accounts and planning pages), by what it is.
enum SearchPage: String, Hashable, Sendable {
    case settings, widgets, schedules, schedule, loans, loan, payees, banks, brokers, holding, currencies, pending, sync, library,
         assistantSettings, accounts
}

enum LearnOpening: Hashable, Sendable {
    case home
    case startHere
    case item
    case milestones
    case checkinReminder
}

/// Forms and pickers search opens for review.
enum SearchForm: String, Hashable, Sendable {
    case addTransaction, addIncome, transfer, addAccount, closeReopen, editAccount, reconciledConfirm, cardPayment, payCard,
         reconcile, accountNote, importBankFile, importYnab, loanSetup, loanEditPlan, loanRecordPayment, loanChangePayment,
         loanScenario, loanCompare, flagNames, feedback, assistant, newBudget, practice, freshStart, trash, backups,
         backupRetention, exportRegister, exportReport, exportYnabPlan, exportYnab, exportBudget, language
}

/// One iOS handler: the key it opens, where, and its visible title in the app's language.
struct SearchHandler: Sendable {
    var key: String
    var target: SearchTarget
    var title: String
    var breadcrumb: [String] = []
}

enum SearchRoutes {
    /// Every destination this app opens. A key missing here fails `SearchRoutesTests`.
    static var handlers: [SearchHandler] {
        let reports = String(localized: "Reports"), budget = String(localized: "Budget"), transactions = String(localized: "Transactions")
        let settings = String(localized: "Settings & data"), sync = String(localized: "Account & sync"), more = String(localized: "More")
        let library = String(localized: "Budget library"), learn = String(localized: "Learn"), accounts = String(localized: "Accounts")
        let loans = String(localized: "Loans"), scheduled = String(localized: "Scheduled")
        func report(_ key: String, _ id: String, _ title: String) -> SearchHandler { SearchHandler(key: key, target: .report(id), title: title, breadcrumb: [reports]) }
        func b(_ key: String, _ opening: BudgetOpening, _ title: String) -> SearchHandler { SearchHandler(key: key, target: .budget(opening), title: title, breadcrumb: [budget]) }
        func r(_ key: String, _ opening: RegisterOpening, _ title: String) -> SearchHandler { SearchHandler(key: key, target: .register(opening), title: title, breadcrumb: [transactions]) }
        func f(_ key: String, _ form: SearchForm, _ title: String, _ crumb: [String]) -> SearchHandler { SearchHandler(key: key, target: .form(form), title: title, breadcrumb: crumb) }
        func s(_ key: String, _ anchor: String, _ title: String) -> SearchHandler {
            SearchHandler(key: key, target: .page(.settings, anchor: anchor), title: title, breadcrumb: [more, settings])
        }
        func a(_ key: String, _ anchor: String?, _ title: String) -> SearchHandler {
            SearchHandler(key: key, target: .page(.sync, anchor: anchor), title: title, breadcrumb: [more, sync])
        }
        return [
            // Reports
            SearchHandler(key: "reports.overview", target: .tab(.reports), title: reports),
            report("report.spending.categories", "categories", String(localized: "Spending by Category")),
            report("report.spending.payees", "payees", String(localized: "Spending by Payee")),
            report("report.spending.trends", "trends", String(localized: "Spending Over Time")),
            report("report.spending.calendar", "calendar", String(localized: "Spending Calendar")),
            report("report.income.incomeExpense", "incomeExpense", String(localized: "Income vs. Spending")),
            report("report.income.sources", "income", String(localized: "Income Sources")),
            report("report.income.cashflow", "cashflow", String(localized: "Cash Flow")),
            report("report.networth.networth", "networth", String(localized: "Net Worth Over Time")),
            report("report.networth.balances", "balances", String(localized: "Net Worth by Account")),
            report("report.balance.balance", "balance", String(localized: "Balance Sheet")),
            report("report.investments.performance", "performance", String(localized: "Investment Performance")),
            report("report.investments.allocation", "allocation", String(localized: "Investment Allocation")),
            report("report.investments.earnings", "investmentIncome", String(localized: "Investment Income & Fees")),
            report("report.savings.balances", ReportTopic.savings, String(localized: "Savings & Deposits")),
            SearchHandler(key: "report.savings.liquidity", target: .report(ReportTopic.liquidity), title: String(localized: "Liquidity"),
                          breadcrumb: [reports, String(localized: "Savings & Deposits")]),
            report("report.forecast.forecast", "forecast", String(localized: "Projected Balances")),
            report("report.forecast.age", "age", String(localized: "Cash Age")),
            report("reports.forecast", "forecast", String(localized: "Forecast gaps")),
            // Budget
            b("budget.month", .month, budget),
            b("budget.unassigned", .unassigned, String(localized: "Unassigned")),
            b("budget.moves", .moves, String(localized: "Movement history")),
            b("budget.moveMoney", .moveMoney, String(localized: "Move money")),
            b("budget.undo", .undo, String(localized: "Undo")),
            b("budget.redo", .redo, String(localized: "Redo")),
            b("budget.quickAssign", .quickAssign, String(localized: "Quick assign")),
            b("budget.reduceOverfunding", .reduceOverfunding, String(localized: "Reduce overfunding")),
            b("budget.onlyAvailable", .onlyAvailable, String(localized: "Only available money")),
            b("budget.snooze", .snooze, String(localized: "Snooze a target")),
            b("budget.newGroup", .newGroup, String(localized: "New group")),
            b("budget.newCategory", .newCategory, String(localized: "New category")),
            b("budget.subcategories", .subcategories, String(localized: "Subcategories")),
            b("budget.forecastTreatment", .forecastTreatment, String(localized: "Forecast treatment")),
            b("budget.category", .category, String(localized: "Category")),
            b("budget.group", .group, String(localized: "Group")),
            b("budget.explain", .explain, String(localized: "How it adds up")),
            b("budget.target", .target, String(localized: "Target")),
            b("budget.categoryNote", .categoryNote, String(localized: "Category note")),
            b("budget.overspent", .overspent, String(localized: "Overspent categories")),
            b("budget.underfunded", .underfunded, String(localized: "Underfunded categories")),
            b("attention.overview", .attention, String(localized: "What needs attention")),
            r("budget.categoryActivity", .categoryActivity, String(localized: "Activity")),
            // Accounts
            SearchHandler(key: "accounts.register", target: .register(.account), title: String(localized: "Account"), breadcrumb: [accounts]),
            f("accounts.add", .addAccount, String(localized: "Add account"), [accounts]),
            f("accounts.closeReopen", .closeReopen, String(localized: "Close or reopen an account"), [accounts]),
            f("accounts.edit", .editAccount, String(localized: "Edit account"), [accounts]),
            f("accounts.reconciledConfirm", .reconciledConfirm, String(localized: "Confirm changes to reconciled entries"), [accounts]),
            f("accounts.note", .accountNote, String(localized: "Account note"), [accounts]),
            f("accounts.cardPayment", .cardPayment, String(localized: "Card payment"), [accounts]),
            f("accounts.payCard", .payCard, String(localized: "Pay a card"), [accounts]),
            f("accounts.reconcile", .reconcile, String(localized: "Reconcile"), [accounts]),
            // Transactions
            f("transactions.add", .addTransaction, String(localized: "Add transaction"), [transactions]),
            f("transactions.addIncome", .addIncome, String(localized: "Add income"), [transactions]),
            f("transactions.transfer", .transfer, String(localized: "Transfer"), [transactions]),
            SearchHandler(key: "transactions.all", target: .tab(.transactions), title: transactions),
            r("transactions.focus", .focus, String(localized: "Transaction")),
            r("transactions.query", .query, String(localized: "Matching transactions")),
            r("transactions.needsCategory", .needsCategory, String(localized: "Needs a category")),
            r("transactions.unapproved", .unapproved, String(localized: "Needs approval")),
            r("transactions.flagged", .flagged, String(localized: "Flagged")),
            r("transactions.splits", .splits, String(localized: "Split transactions")),
            r("transactions.inflow", .inflow, String(localized: "Money in")),
            r("transactions.outflow", .outflow, String(localized: "Money out")),
            r("transactions.transfers", .transfers, String(localized: "Transfers")),
            r("transactions.savedView", .savedView, String(localized: "Saved view")),
            r("transactions.savedViewRepair", .savedViewRepair, String(localized: "Repair saved view")),
            r("savedViews.repair", .savedViewRepair, String(localized: "Saved views to repair")),
            r("payees.history", .payee, String(localized: "Payee history")),
            // Schedules
            SearchHandler(key: "schedules.list", target: .page(.schedules, anchor: nil), title: scheduled, breadcrumb: [more]),
            SearchHandler(key: "schedules.template", target: .page(.schedule, anchor: nil), title: String(localized: "Scheduled transaction"), breadcrumb: [more, scheduled]),
            SearchHandler(key: "schedules.occurrence", target: .page(.schedule, anchor: "date"), title: String(localized: "Scheduled date"), breadcrumb: [more, scheduled]),
            SearchHandler(key: "schedules.missed", target: .page(.schedules, anchor: "missed"), title: String(localized: "Missed payments"), breadcrumb: [more, scheduled]),
            SearchHandler(key: "bills.funding", target: .page(.schedules, anchor: "funding"), title: String(localized: "Bills to fund"), breadcrumb: [more, scheduled]),
            // Loans
            SearchHandler(key: "loans.details", target: .page(.loan, anchor: nil), title: String(localized: "Loan details"), breadcrumb: [more, loans]),
            SearchHandler(key: "loans.repairs", target: .page(.loans, anchor: "repairs"), title: String(localized: "Loans to review"), breadcrumb: [more]),
            f("loans.setup", .loanSetup, String(localized: "Set up a payoff plan"), [more, loans]),
            f("loans.editPlan", .loanEditPlan, String(localized: "Edit plan"), [more, loans]),
            f("loans.recordPayment", .loanRecordPayment, String(localized: "Record a loan payment"), [more, loans]),
            f("loans.changePayment", .loanChangePayment, String(localized: "Change the monthly payment"), [more, loans]),
            f("loans.scenario", .loanScenario, String(localized: "Try a one-off payment"), [more, loans]),
            f("loans.compare", .loanCompare, String(localized: "Compare loans"), [more, loans]),
            // Payees and investments
            SearchHandler(key: "payees.rules", target: .page(.payees, anchor: nil), title: String(localized: "Payees & rules"), breadcrumb: [more]),
            SearchHandler(key: "payees.bankNames", target: .page(.payees, anchor: "bankNames"), title: String(localized: "Bank names"), breadcrumb: [more, String(localized: "Payees & rules")]),
            f("settings.flagNames", .flagNames, String(localized: "Flag names"), [more, settings]),
            SearchHandler(key: "investments.holding", target: .page(.holding, anchor: nil), title: String(localized: "Holding"), breadcrumb: [accounts]),
            SearchHandler(key: "investments.currencies", target: .page(.currencies, anchor: nil), title: String(localized: "Currency balances"), breadcrumb: [accounts]),
            SearchHandler(key: "investments.pending", target: .page(.pending, anchor: nil), title: String(localized: "Pending investment activity"), breadcrumb: [accounts]),
            // Imports and connections
            f("imports.bankFile", .importBankFile, String(localized: "Import bank file"), [more]),
            SearchHandler(key: "imports.bankSync", target: .page(.banks, anchor: nil), title: String(localized: "Bank connections"), breadcrumb: [more]),
            SearchHandler(key: "imports.simplefin", target: .page(.banks, anchor: "simplefin"), title: "SimpleFIN", breadcrumb: [more, String(localized: "Bank connections")]),
            SearchHandler(key: "imports.ibkr", target: .page(.brokers, anchor: "ibkr"), title: "Interactive Brokers", breadcrumb: [more, String(localized: "Investments")]),
            f("imports.ynab", .importYnab, String(localized: "Import from YNAB"), [more]),
            SearchHandler(key: "sync.review", target: .page(.sync, anchor: nil), title: String(localized: "Sync to review"), breadcrumb: [more, sync]),
            SearchHandler(key: "imports.review", target: .page(.banks, anchor: "review"), title: String(localized: "Imports to review"), breadcrumb: [more, String(localized: "Bank connections")]),
            // Account & sync
            a("account.settings", nil, String(localized: "Account")),
            a("account.devices", "devices", String(localized: "Devices")),
            a("account.recovery", "recovery", String(localized: "Recovery")),
            a("account.moveSync", "moveSync", String(localized: "Move to the new sync")),
            a("account.sync", "sync", String(localized: "Sync")),
            a("account.billing", "billing", String(localized: "subscription.plan", defaultValue: "Plan")),
            a("account.delete", "delete", String(localized: "Delete account")),
            // Library and data
            SearchHandler(key: "library.open", target: .page(.library, anchor: nil), title: library, breadcrumb: [more]),
            f("library.create", .newBudget, String(localized: "New budget"), [more, library]),
            f("library.practice", .practice, String(localized: "Practice budget"), [more, learn]),
            f("library.freshStart", .freshStart, String(localized: "Start over"), [more, library]),
            f("library.trash", .trash, String(localized: "Trash"), [more, library]),
            f("data.backups", .backups, String(localized: "Backups"), [more, library]),
            f("data.backupRetention", .backupRetention, String(localized: "Backup retention"), [more, library]),
            f("export.register", .exportRegister, String(localized: "Export transactions"), [transactions]),
            f("export.report", .exportReport, String(localized: "Export a report"), [more, settings]),
            f("export.ynabPlan", .exportYnabPlan, String(localized: "Export the plan for YNAB"), [more, settings]),
            f("export.ynab", .exportYnab, String(localized: "Export for YNAB"), [more, settings]),
            f("export.budget", .exportBudget, String(localized: "Full backup file"), [more, settings]),
            // App settings
            s("settings.theme", "theme", String(localized: "Theme")),
            f("settings.language", .language, String(localized: "Language"), [more, settings]),
            s("settings.currency", "currency", String(localized: "Currency")),
            s("settings.numberFormat", "numberFormat", String(localized: "Number format")),
            s("settings.dateFormat", "dateFormat", String(localized: "Date format")),
            s("settings.hideAmounts", "hideAmounts", String(localized: "Hide amounts in the app")),
            f("settings.feedback", .feedback, String(localized: "Send feedback"), [more, settings]),
            SearchHandler(key: "settings.widgets", target: .page(.widgets, anchor: nil), title: String(localized: "Widgets"), breadcrumb: [more, settings]),
            // The short-bill window is the widgets' setting on iPhone and iPad.
            SearchHandler(key: "settings.dueWithin", target: .page(.widgets, anchor: "dueWithin"), title: String(localized: "Due within"),
                          breadcrumb: [more, settings, String(localized: "Widgets")]),
            f("assistant.open", .assistant, String(localized: "Assistant"), []),
            SearchHandler(key: "assistant.settings", target: .page(.assistantSettings, anchor: nil), title: String(localized: "Assistant settings"), breadcrumb: [more]),
            // Learn and help
            SearchHandler(key: "learn.home", target: .learn(.home), title: learn, breadcrumb: [more]),
            SearchHandler(key: "learn.startHere", target: .learn(.startHere), title: String(localized: "Start here"), breadcrumb: [more, learn]),
            SearchHandler(key: "learn.item", target: .learn(.item), title: learn, breadcrumb: [more]),
            SearchHandler(key: "learn.milestones", target: .learn(.milestones), title: String(localized: "First month"), breadcrumb: [budget]),
            b("learn.checkin", .checkin, String(localized: "Weekly check-in")),
            SearchHandler(key: "learn.checkinReminder", target: .learn(.checkinReminder), title: String(localized: "Check-in reminder"), breadcrumb: [more, learn]),
            SearchHandler(key: "help.contextual", target: .help, title: String(localized: "Help")),
        ]
    }

    /// The handler for a key, if this app has one.
    static func handler(_ key: String) -> SearchHandler? { handlers.first { $0.key == key } }

    /// Keys a capability this build lacks takes out, with why (the route test reads them).
    /// `bankMessages` is Android's alone and has no iOS key; the rest are all handled.
    static let excluded: [String: String] = [:]

    /// The capabilities this build has: what search may offer (`registry::CAPABILITIES`).
    static func capabilities(signedIn: Bool) -> [String] {
        // Sign-in, billing and bank sync are this app's; Interactive Brokers, the assistant and the
        // widgets too. Updates come from the App Store, AI connectors are the desktop's and Bank
        // messages Android's.
        ["assistant", "cloudAccount", "billing", "bankSync", "ibkr", "widgets"]
    }

    /// The handler list sent in every `SearchContext`: keys with this app's titles.
    static var handlerInfo: [SearchHandlerInfo] {
        handlers.map { SearchHandlerInfo(key: $0.key, title: $0.title, breadcrumb: $0.breadcrumb) }
    }
}
