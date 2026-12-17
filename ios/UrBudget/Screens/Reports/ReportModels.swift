import Foundation

// MARK: Report models

struct ReportTile: Hashable, Sendable {
    var label: String
    var value: String
    var note: String? = nil
    var tone: ReportTone = .none
}

struct ReportMiniSeries: Hashable, Sendable {
    var label: String
    var color: Int
    var values: [Int64]
    /// Each value as text, for VoiceOver.
    var texts: [String]
}

struct ReportMiniBarsModel: Hashable, Sendable {
    var labels: [String]
    var series: [ReportMiniSeries]
    /// Each month's title, for the figure a card shows while a finger is on that month.
    var titles: [String] = []
    /// Each series' figure in short, for the labels on the highest and latest columns.
    var short: [[String]] = []
    /// The month still under way (drawn lighter), or -1.
    var partial = -1
    var top: Int64 { Swift.max(0, series.flatMap(\.values).max() ?? 0) }
    var bottom: Int64 { Swift.min(0, series.flatMap(\.values).min() ?? 0) }
}

struct ReportSlice: Identifiable, Hashable, Sendable {
    var key: String
    var label: String
    var value: Int64
    var valueText: String
    var color: Int
    /// Mixes its colour toward white (above 0) or black (below): a category is a tint of its group's colour.
    var tint: Double = 0
    var id: String { key }
}

struct ReportBarRow: Identifiable, Hashable, Sendable {
    var key: String
    var label: String
    var valueText: String
    var detail: String?
    var color: Int?
    var fraction: Double
    var drill = false
    /// A line under its name: a currency's own amount, or a category's group.
    var note: String? = nil
    /// As a slice's: a category is a tint of its group's colour.
    var tint: Double = 0
    var id: String { key }
}

struct ReportDivRow: Identifiable, Hashable, Sendable {
    var key: String
    var label: String
    var valueText: String
    var detail: String
    var fraction: Double
    var color: Int
    var id: String { key }
}

struct ReportTreemapItem: Identifiable, Hashable, Sendable {
    var key: String
    var label: String
    var value: Int64
    var valueText: String
    var detail: String
    var more: String
    var level: Int
    /// The colour of the group most of it went to, as the donut and the month chart colour it.
    var color: Int = ReportColors.other
    var id: String { key }
}

/// What a report figure's transactions are: a category, payee, day or income source over a range.
struct ReportDrillTarget: Hashable, Sendable {
    var title: String
    var dimension: String
    var key: String
    var from: String? = nil
    var to: String? = nil
}

/// How a row of a report's list is set; `note` is a sentence under the figures, at its full length.
enum ReportRowStyle: Hashable, Sendable { case plain, section, group, child, total, net, muted, note }

/// A row of a report's list: a month, an account, a source.
struct ReportFigureRow: Identifiable, Hashable, Sendable {
    var key: String
    var title: String
    var value = ""
    var subtitle: String? = nil
    var tone: ReportTone = .none
    var style: ReportRowStyle = .plain
    var drill: ReportDrillTarget? = nil
    var expand: String? = nil
    /// Rows next to each other with the same `fold` are one list inside a table: nine or more show six until the rest are asked for.
    var fold: String? = nil
    var bar: Double? = nil
    var barOrigin = 0.0
    var barColor = 0
    var security: String? = nil
    var positionAccount: String? = nil
    var id: String { key }
}

/// A run of a table's rows: one list that folds (`ReportFigureRow.fold`), or rows that don't.
struct ReportRowRun: Identifiable, Hashable, Sendable {
    var id: String
    var rows: [ReportFigureRow]
    var folds: Bool
}

struct ReportChanges: Hashable, Sendable {
    var title: String
    var aside: String
    var rows: [ReportDivRow]
    var legend: [ReportLegendItem]
}

struct ReportCategoryModel: Hashable, Sendable {
    var group: String?
    /// Every category on one ring, in place of the groups.
    var flat = false
    var tiles: [ReportTile]
    var slices: [ReportSlice]
    var centerValue: String
    var centerLabel: String
    var rows: [ReportBarRow]
    var help: String
    var changes: ReportChanges?
}

struct ReportPayeeRow: Identifiable, Hashable, Sendable {
    var key: String
    var name: String
    var label: String
    var amountText: String
    var detail: String
    var id: String { key }
}

struct ReportPayeeModel: Hashable, Sendable {
    var tiles: [ReportTile]
    var title: String
    var aside: String
    var map: [ReportTreemapItem]
    var help: String
    var more: String?
    var rows: [ReportPayeeRow]
    /// The groups the tiles are coloured by, in budget order.
    var legend: [ReportLegendItem] = []
}

struct ReportOverTimeModel: Hashable, Sendable {
    var byGroup: Bool
    var tiles: [ReportTile]
    var chart: ReportColumnModel
    var legend: [ReportLegendItem]
    var rows: [ReportFigureRow]
    /// A pinned month's categories, largest first, each opening its transactions that month (as the desktop's Over time).
    var monthCategories: [String: [ReportFigureRow]] = [:]
}

struct ReportHeatMonth: Hashable, Sendable {
    var index: Int
    var text: String
}

struct ReportHeatModel: Hashable, Sendable {
    var days: [String]
    var levels: [Int]
    var lead: Int
    var weeks: Int
    var months: [ReportHeatMonth]
    var weekdayLabels: [String]
    var titles: [String]
    var amounts: [String]
    var spent: [Bool]
}

struct ReportCalendarModel: Hashable, Sendable {
    var tiles: [ReportTile]
    var heat: ReportHeatModel?
    var weekdays: ReportColumnModel
    var biggest: [ReportFigureRow]
}

struct ReportIncomeExpenseModel: Hashable, Sendable {
    var tiles: [ReportTile]
    var help: String
    var chart: ReportColumnModel
    var legend: [ReportLegendItem]
    var rate: ReportLinesModel
    var cumulative: ReportLinesModel
    var table: [ReportFigureRow]
    var children: [String: [ReportFigureRow]]
    var months: [ReportFigureRow]
}

struct ReportIncomeModel: Hashable, Sendable {
    var tiles: [ReportTile]
    var slices: [ReportSlice]
    var centerValue: String
    var bars: [ReportBarRow]
    var chartHelp: String?
    var monthly: ReportColumnModel?
    var legend: [ReportLegendItem]
    var sources: [ReportFigureRow]
    var sourcesHelp: String?
}

struct ReportCashFlowModel: Hashable, Sendable {
    var tiles: [ReportTile]
    var chart: ReportColumnModel
    var legend: [ReportLegendItem]
    var running: ReportLinesModel
    var months: [ReportFigureRow]
    var help: String
}

/// One month of net worth, as amounts: its rows are worded only for the month pinned
/// (`ReportNetWorthModel.monthRows`), not for every month of a long range as the report is built.
struct ReportNetWorthMonth: Hashable, Sendable {
    var start: Int64
    var market: Int64
    var rest: Int64
    var end: Int64
    /// Each shown account's balance at the month's start and end, in `ReportNetWorthModel.accounts` order.
    var from: [Int64]
    var to: [Int64]
}

/// The months and tracked accounts a figure's performance is of, for the page a link opens.
struct ReportPerformanceScope: Hashable, Sendable {
    var from: String
    var to: String
    var accounts: [String]
}

struct ReportNetWorthModel: Hashable, Sendable {
    var months: [String: ReportNetWorthMonth] = [:]
    /// Where Performance can be opened from here: the tracked accounts these figures count.
    var performance: ReportPerformanceScope? = nil
    var currency = ""
    var tiles: [ReportTile]
    var chart: ReportColumnModel
    var legend: [ReportLegendItem]
    var change: ReportColumnModel
    var changeLegend: [ReportLegendItem]
    var dates: String
    var accounts: [ReportFigureRow]
}

struct SecurityDetail: Hashable, Sendable {
    var title: String
    var kind: String
    var instrument: String
    var currency: String
    var rows: [ReportFigureRow]
    var positions: [ReportFigureRow]
    var payments: [ReportFigureRow]
    /// Each position's value by account, as an amount, to add up the ones picked.
    var values: [String: Int64] = [:]
    var amounts: [ReportPosition] = []
    var budgetCurrency = ""
    var basis: Int64 = 0
    var basisLabel = ""
    /// Reports from before the position breakdown still identify the accounts owning a holding.
    var accountIDs: Set<String> = []

    func isHeld(in accounts: Set<String>) -> Bool {
        amounts.isEmpty ? !accountIDs.isDisjoint(with: accounts) : amounts.contains { accounts.contains($0.account) }
    }

    /// An account or a grouped Other slice keeps the originating report's denominator.
    func summary(for accounts: Set<String>?) -> [ReportFigureRow] {
        guard let accounts else { return rows }
        if amounts.isEmpty { return accountIDs.isEmpty || isHeld(in: accounts) ? rows : [] }
        let selected = amounts.filter { accounts.contains($0.account) }
        guard !selected.isEmpty, let identity = rows.first else { return [] }
        let cost = selected.allSatisfy { $0.cost != nil } ? selected.compactMap(\.cost).reportSum : nil
        let gain = cost != nil && selected.allSatisfy { $0.gain != nil } ? selected.compactMap(\.gain).reportSum : nil
        let rate: Double? = cost.flatMap { cost in cost == 0 ? nil : gain.map { Double($0) / abs(Double(cost)) } }
        return ReportMath.securityRows(identity.title, value: selected.map(\.value).reportSum, cost: cost, gain: gain, rate: rate,
                                       currency: budgetCurrency, basis: basis, label: basisLabel)
    }
}

/// The positive and negative sides share one scale within each statement section.
struct ReportSheetScale {
    let span: Double
    let zero: Double
    init(_ amounts: [Int64]) {
        let low = min(0, Double(amounts.min() ?? 0))
        span = max(1, max(0, Double(amounts.max() ?? 0)) - low)
        zero = abs(low) / span
    }
}

/// A card of figures under a report's statement, as the app's other sections are: its title with
/// its headline figure across from it, its rows (the last may be a total), and one footnote under them.
struct ReportFigureCard: Hashable, Sendable {
    var title: String
    var figure: String
    var tone: ReportTone = .none
    var rows: [ReportFigureRow]
    var footnote: String? = nil
}

struct ReportBalanceSheetModel: Hashable, Sendable {
    var byAccount: [ReportFigureRow] = []
    var securities: [String: SecurityDetail] = [:]
    /// Where Performance can be opened from the investment change: its tracked accounts and months.
    var performance: ReportPerformanceScope? = nil
    /// How the tracked investments changed: where they started, the money put in, the gain and where
    /// they ended, as the Performance report words them. Nil without tracked investments.
    var investmentChange: ReportFigureCard? = nil
    /// The cash on hand, split into the budget's, the brokers' and any other, and how long the
    /// budget's would last.
    var cash: ReportFigureCard? = nil
    /// Net worth, with its change in the period; then total assets, and total liabilities with
    /// their share of the assets.
    var tiles: [ReportTile]
    var ownTotal: String
    var own: [ReportBarRow]
    var oweTotal: String
    var owe: [ReportBarRow]
    var statementAside: String
    var dates: String
    var statement: [ReportFigureRow]
    var help: String
}

struct ReportAccountChip: Identifiable, Hashable, Sendable {
    var id: String
    var name: String
    var slot: Int?
    var enabled: Bool
}

struct ReportBalancesModel: Hashable, Sendable {
    var tiles: [ReportTile]
    var chips: [ReportAccountChip]
    var chosen: [String: Int]
    var chart: ReportLinesModel?
    var legend: [ReportLegendItem]
    var rows: [ReportFigureRow]
}

struct ReportAgeModel: Hashable, Sendable {
    var tiles: [ReportTile]
    var chart: ReportLinesModel
    var rows: [ReportFigureRow]
}

/// How the accounts with holdings did over the range, together and one by one.
struct ReportPerformanceModel: Hashable, Sendable {
    /// Each month's split by account, as amounts: worded only for the month pinned (`monthRows`).
    var splits: [String: [ReportAccountSplit]] = [:]
    var currency = ""
    var cumulative: ReportLinesModel? = nil
    var returns: ReportLinesModel? = nil
    var tiles: [ReportTile]
    /// Each month's value by account, under a line of the money put in.
    var value: ReportColumnModel
    var valueLegend: [ReportLegendItem]
    var gain: ReportColumnModel
    /// The accounts whose gains land in the month they're next updated.
    var gainNote: String?
    var dates: String
    var accounts: [ReportFigureRow]
    /// Under each account's row: how it's kept up to date, then its start, money put in, gain and end.
    var details: [String: [ReportFigureRow]]
    var notes: [String]
}

/// One account's month of performance, as amounts.
struct ReportAccountSplit: Hashable, Sendable {
    var account: String
    var title: String
    var start: Int64
    var put: Int64
    var gain: Int64
    var end: Int64
}

extension ReportPerformanceModel {
    /// The pinned month's account rows: each one's value at the month's end, with its start, the
    /// money put in and its gain; nil where the month isn't split by account.
    func monthRows(_ month: String) -> [ReportFigureRow]? {
        guard let splits = splits[month] else { return nil }
        let currency = currency
        return splits.map { split in
            let start = Money.format(split.start, currency: currency)
            let put = ReportBudget.signed(split.put, currency: currency)
            let gain = ReportBudget.signed(split.gain, currency: currency)
            let note = [String(localized: "Start \(start)"), String(localized: "Money put in \(put)"), String(localized: "Gain \(gain)")]
            return ReportFigureRow(key: split.account, title: split.title, value: Money.format(split.end, currency: currency),
                                   subtitle: note.joined(separator: " · "))
        }
    }
}

extension ReportNetWorthModel {
    /// The pinned month's rows: where net worth started, what markets and everything else added,
    /// where it ended, then each account's change; nil for a month these figures don't have.
    func monthRows(_ month: String) -> [ReportFigureRow]? {
        guard let figures = months[month] else { return nil }
        let currency = currency
        let money = { (cents: Int64) in Money.format(cents, currency: currency) }
        let signed = { (cents: Int64) in ReportBudget.signed(cents, currency: currency) }
        let changes = [
            ReportFigureRow(key: "__opening", title: String(localized: "Starting value"), value: money(figures.start)),
            ReportFigureRow(key: "__market", title: String(localized: "From markets"), value: signed(figures.market)),
            ReportFigureRow(key: "__rest", title: String(localized: "Everything else"), value: signed(figures.rest)),
            ReportFigureRow(key: "__networth", title: String(localized: "Net worth"), value: money(figures.end), style: .total),
        ]
        // The accounts' rows come first in `accounts`, in the order of the month's balances.
        return changes + accounts.prefix(figures.from.count).enumerated().map { i, account -> ReportFigureRow in
            let a = figures.from[i]
            let b = i < figures.to.count ? figures.to[i] : 0
            return ReportFigureRow(key: account.key, title: account.title, value: signed(b &- a), subtitle: ReportMath.fromTo(money(a), money(b)))
        }
    }
}

/// The holdings split one way (by kind, by account or by currency): the ring's slices and the ranked list under it.
struct ReportAllocationRing: Hashable, Sendable {
    var amounts: [String: Int64] = [:]
    var slices: [ReportSlice]
    var rows: [ReportBarRow]
}

/// What the accounts hold today, together.
struct ReportAllocationModel: Hashable, Sendable {
    var securities: [String: SecurityDetail] = [:]
    var byType: ReportAllocationRing? = nil
    var reconciliation: [String] = []
    var currency = ""
    var tiles: [ReportTile]
    var total: String
    /// "Prices from 2026-11-17": the oldest prices among the accounts.
    var asOf: String?
    var byKind: ReportAllocationRing
    var byAccount: ReportAllocationRing
    var byCurrency: ReportAllocationRing
    /// The holdings, merged across accounts, largest first.
    var holdings: [ReportFigureRow]
    var notes: [String]
}

/// What the accounts earned and were charged over the range.
struct ReportInvestmentIncomeModel: Hashable, Sendable {
    var monthRows: [String: [ReportFigureRow]] = [:]
    var securities: [String: SecurityDetail] = [:]
    var tiles: [ReportTile]
    /// Whether any account has income on record.
    var reporting: Bool
    var chart: ReportColumnModel?
    var legend: [ReportLegendItem]
    var months: [ReportFigureRow]
    var lines: [ReportFigureRow]
    /// Each account's net, with what it earned and the tax, fees and commissions it was charged; empty unless several accounts report income.
    var accounts: [ReportFigureRow]
    /// The dividends each holding paid, largest first.
    var holdings: [ReportFigureRow]
    /// The accounts that report no income or costs.
    var note: String?
}

/// A report's body, ready to lay out. Forecast has its own data and model; the Investments reports
/// are built from the engine's investments report (`ReportMath.investmentsView`).
enum ReportBody: Hashable, Sendable {
    case categories(ReportCategoryModel)
    case payees(ReportPayeeModel)
    case trends(ReportOverTimeModel)
    case calendar(ReportCalendarModel)
    case incomeExpense(ReportIncomeExpenseModel)
    case income(ReportIncomeModel)
    case cashflow(ReportCashFlowModel)
    case networth(ReportNetWorthModel)
    case balance(ReportBalanceSheetModel)
    case balances(ReportBalancesModel)
    case age(ReportAgeModel)
    case performance(ReportPerformanceModel)
    case allocation(ReportAllocationModel)
    case investmentIncome(ReportInvestmentIncomeModel)

    var id: String {
        switch self {
        case .categories: return "categories"
        case .payees: return "payees"
        case .trends: return "trends"
        case .calendar: return "calendar"
        case .incomeExpense: return "incomeExpense"
        case .income: return "income"
        case .cashflow: return "cashflow"
        case .networth: return "networth"
        case .balance: return "balance"
        case .balances: return "balances"
        case .age: return "age"
        case .performance: return "performance"
        case .allocation: return "allocation"
        case .investmentIncome: return "investmentIncome"
        }
    }
}

/// What a report needs besides the engine's figures: its range, accounts and today.
struct ReportScope: Hashable, Sendable {
    var from: String
    var to: String
    var accounts: Set<String>
    var someCategories: Bool
    /// Today, as an ISO day.
    var today: String
    var weekStart: Int
}

/// A report's own choices: the group drilled into, every category on one ring, by group or total,
/// the accounts on the chart.
struct ReportOptions: Hashable, Sendable {
    var group: String? = nil
    var flat = false
    var byGroup = true
    var chartAccounts: [String: Int]? = nil
}

/// An account on the balance sheet: its section, its side, and balances as amounts held or owed.
/// `marginStart` and `marginEnd` are what it owed its broker besides, which its balance is net of
/// and `start` and `end` are not.
struct ReportSheetLine: Equatable, Sendable {
    var account: ReportAccount
    var section: String
    var debt: Bool
    var start: Int64
    var end: Int64
    var marginStart: Int64 = 0
    var marginEnd: Int64 = 0
}

/// A line of the statement: an account, or the part of one that is in a section. Its start is nil
/// where what the account held then isn't kept.
struct ReportSheetPart: Equatable, Sendable {
    var key: String
    var title: String
    var section: String
    var start: Int64?
    var end: Int64
    /// A line under the title: a holding's instrument, symbol and own-currency amount, or the cash at a broker by currency.
    var line: String? = nil
    /// An account's holdings of one kind, which today's holdings themselves can stand in for.
    var kind = false
    var account: String? = nil
    var security: String? = nil
}

/// What is owned by what the money is in, and the accounts the notes under the statement name.
struct ReportSheetSplit: Equatable, Sendable {
    var parts: [ReportSheetPart]
    /// Accounts broken down at the end, whose start isn't kept.
    var noStart: [String]
    /// Accounts with holdings that can't be broken down at the range's end.
    var whole: [String]
    /// Today's holdings, by the section they stand in for that section's account lines of their kinds.
    var holdings: [String: [ReportSheetPart]] = [:]
}

/// A part of a bar split in parts: its name, its amount, its colour and its weight in the bar.
struct ReportSpendRow: Identifiable, Hashable, Sendable {
    var key: String
    var label: String
    var valueText: String
    var color: Int
    var weight: Int64
    var id: String { key }
}

/// A card of the Reports overview: a report (by its id), its headline figure with a short note,
/// and its small chart: columns by month, one bar split in parts, or a line ahead.
struct ReportOverviewCard: Identifiable, Hashable, Sendable {
    var id: String
    var figure: String
    var negative = false
    var note: String? = nil
    var noteTone: ReportTone = .none
    var bars: ReportMiniBarsModel? = nil
    var parts: [ReportSpendRow]? = nil
    var line: ReportLinesModel? = nil
}

/// The Reports overview: a card for each report, in the reports' order.
struct ReportOverviewModel: Hashable, Sendable {
    var cards: [ReportOverviewCard]
}

struct ReportForecastEvent: Equatable, Sendable {
    var date: String
    var amount: Int64
    var payee: String
    var accountId: String
    var peerId: String?
    var categoryId: String?
    var scheduleId: String?
    /// Money moved to or from an investment account, which Reports doesn't count as spending.
    var invested = false
    /// What Reports count of it as spending (refunds negative): its parts in a category and those that need one.
    var spending: Int64 = 0
    /// Money out with no category, not taken from Unassigned on purpose.
    var needsCategory = false
    /// Already due and not entered (B02): its original due date (the earliest of `count`), counted on the first future day.
    var dueDate: String?
    var count = 1
}

/// A bill from a target on its due date (with its category), income on payday, or (`kind` "loan")
/// what a loan's plan asks beyond its entered and scheduled payments (funding.rs). `dueDate` is
/// the original due date when `date` isn't it.
struct ReportPlannedEvent: Equatable, Sendable {
    var date: String
    var amount: Int64
    var categoryId: String?
    var kind = "bill"
    var loanAccountId: String?
    var dueDate: String?
    var count = 1
}

/// Unentered money already due (B02): a schedule's occurrences or a loan's installments, grouped,
/// with the original `dueDate` (earliest) and `latest`; `date` is the first future day it's counted
/// on, nil when it isn't (income until entered, or a forecast ending today).
struct ReportForecastDue: Equatable, Sendable {
    var kind: String
    var scheduleId: String?
    var loanAccountId: String?
    var payee: String
    var accountId: String
    var categoryId: String?
    var amount: Int64
    var dueDate: String
    var latest: String
    var count: Int
    var date: String?
}

/// What the forecast assumes beyond the known transactions (the engine's ahead.rs): everyday
/// spending a month spread over each day, what it would be untyped (`suggested`) and where that
/// comes from, the income it adds and on what payday, and the bills and income it plans.
/// `change` is what all this adds to the known balance by the end of each day from today.
struct ReportForecastAhead: Equatable, Sendable {
    var everyday: Int64 = 0
    var suggested: Int64 = 0
    var everydaySource = "none"
    var everydayTyped = false
    var historyMonths = 0
    var historySpending: Int64 = 0
    var covered: Int64 = 0
    var income: Int64 = 0
    var incomeMonthly: Int64 = 0
    var incomeSource = "none"
    var payday: Int?
    var paydayTyped = false
    var wholeBudget = false
    var planned: [ReportPlannedEvent] = []
    var change: [Int64] = []
}

struct ReportForecastData: Sendable {
    var balances: ReportAmounts
    var events: [ReportForecastEvent]
    var recentSpending: Int64
    var ahead = ReportForecastAhead()
    var dueNow: [ReportForecastDue] = []
    /// A planned loan couldn't be projected.
    var incomplete = false
}

/// A line of Coming up: a known transaction, or a bill or income from the plan.
struct ReportForecastItem: Sendable {
    var date: String
    var amount: Int64
    var event: ReportForecastEvent?
    var planned: ReportPlannedEvent?
}

/// The known part of a forecast and what it assumes: chosen accounts, their events, the balance at
/// the end of each day, and Coming up's lines with the balance after each.
struct ReportForecastPlan: Sendable {
    var ids: [String]
    var events: [ReportForecastEvent]
    var opening: Int64
    var ahead: ReportForecastAhead
    var days: [String]
    var knownLine: [Int64]
    var items: [ReportForecastItem]
    var balances: [Int64]
}

struct ReportForecastRow: Identifiable, Hashable, Sendable {
    var key: String
    var title: String
    var detail: String
    var amount: String
    var amountPositive: Bool
    var balance: String
    var balanceNegative: Bool
    /// "due 17 Dec" or "3 due since 10 Oct" for money already due, else nil.
    var due: String?
    /// A planned loan payment's loan: the row opens its payoff plan (brief 06).
    var loanAccountId: String?
    var id: String { key }
}

/// A line of Due now (B02): the payee or loan, its due date(s), the amount, and where (or whether) the line counts it.
struct ReportForecastDueRow: Identifiable, Hashable, Sendable {
    var key: String
    var title: String
    var due: String
    var amount: String
    var amountPositive: Bool
    var counted: String
    var id: String { key }
}

struct ReportForecastModel: Hashable, Sendable {
    var tiles: [ReportTile]
    var chart: ReportLinesModel
    var legend: [ReportLegendItem]
    var everyday: Int64
    var everydayText: String
    var suggestion: String?
    var help: String
    var count: String
    var rows: [ReportForecastRow]
    /// The income it assumes a month (before what's scheduled is taken off), what that is, and when it comes.
    var income: Int64 = 0
    var incomeText = ""
    var incomeHelp = ""
    var payday: Int?
    /// Expected income and targets count only when the forecast is of every open budget account.
    var wholeBudget = true
    var footnote = ""
    /// The budget's expected income when that's what it goes by; nil when it goes by what came in.
    var expected: Int64?
    /// What is due now and not entered (B02), and whether a planned loan couldn't be projected.
    var dueNow: [ReportForecastDueRow] = []
    var incomplete = false
}

struct ReportDrillLine: Identifiable, Hashable, Sendable {
    var key: String
    var transactionId: String
    var payee: String
    var detail: String
    var amount: String
    var positive: Bool
    var id: String { key }
    /// The subcategory the line counts under (the details' `subcategoryId`), nil for its category's own.
    var subcategoryId: String? = nil
    /// What it adds to the figure, as the engine counts it (spending positive), for a narrowed total.
    var counted: Int64 = 0
}

/// Which of a category's lines a drill shows: all of them, the ones with no subcategory, or one
/// child's. The register and saved views say it the same way (`RegisterIndex.Filter.subcategory`).
enum SubcategoryChoice: Hashable, Sendable {
    case all, plain, child(String)

    /// The register's and saved views' word for it: empty for all, `plain`'s own, or the child's id.
    static let plainKey = "__plain"
    init(key: String) { self = key.isEmpty ? .all : key == Self.plainKey ? .plain : .child(key) }
    var key: String {
        switch self { case .all: ""; case .plain: Self.plainKey; case .child(let id): id }
    }
    /// The engine's selector (none for all).
    var selector: JSON? {
        switch self {
        case .all: nil
        case .plain: ["mode": "none"]
        case .child(let id): ["mode": "id", "id": .string(id)]
        }
    }
    /// Whether a line with this child (nil for a plain one) is among the choice's.
    func takes(_ child: String?) -> Bool {
        switch self { case .all: true; case .plain: child == nil; case .child(let id): child == id }
    }
    /// The choice while it still holds for `parent`: a child gone or moved falls back to all of it.
    func current(in index: SubcategoryIndex, parent: String) -> SubcategoryChoice {
        if case .child(let id) = self, !index.children(parent).contains(where: { $0.id == id }) { return .all }
        return self
    }
    /// Whether `parent`'s drill lists its spending by subcategory: it can have them and has some (archived ones count).
    static func has(_ index: SubcategoryIndex, parent: String) -> Bool { index.canHaveChildren(parent) && !index.children(parent).isEmpty }
}

/// A row of a category's breakdown: a child, or its spending with none (`id` nil).
struct ReportSubcategoryRow: Identifiable, Hashable, Sendable {
    var subcategoryId: String?
    var name: String
    var archived: Bool
    var amount: String
    var count: Int
    var negative: Bool
    var id: String { subcategoryId ?? SubcategoryChoice.plainKey }
    var choice: SubcategoryChoice { subcategoryId.map(SubcategoryChoice.child) ?? .plain }
}

/// An ordinary category's Spending by subcategory beside its budget month's Activity (Request 35,
/// plan section 4.2): the engine's breakdown for that month, every eligible account and no report's
/// exclusions. `total` is Spending (positive spent, refunds negative); `excluded` is the Activity it
/// leaves out (money moved to or from investments), signed as Activity is, zero when there's none.
/// Never a child's available, assigned or progress: those are the category's alone.
struct ActivitySpending: Equatable, Sendable {
    struct Row: Identifiable, Equatable, Sendable {
        /// The child, or the category's own lines (`.plain`), as the register filters them.
        var choice: SubcategoryChoice
        var name: String
        var archived: Bool
        var amount: Int64
        var id: String { choice.key }
    }
    var total: Int64
    var rows: [Row]
    var excluded: Int64
}

struct ReportDrillModel: Sendable {
    var range: String
    var figureLabel: String
    var figure: String
    var count: String
    var average: String
    var lines: [ReportDrillLine]
    /// The saved records the lines open, from the snapshot the figures came from.
    var records: [String: JSON]
}

private struct ReportDrillEntry {
    var transaction: JSON
    var index: Int
    var date: String
    var payee: String
    var account: String
    var category: String
    var amount: Int64
    var subcategoryId: String? = nil
}

// MARK: Builders

extension ReportMath {
    private static let moneyAxis: (Double) -> String = { compactMoney($0) }

    private static func chosen(_ accounts: Set<String>, _ id: String) -> Bool { accounts.isEmpty || accounts.contains(id) }

    /// Totals by group, or by category within one group; `flat`, by category across every group.
    static func totalsBy(_ categories: ReportAmounts, _ ctx: ReportBudget, group: String?, flat: Bool = false) -> ReportAmounts {
        var out = ReportAmounts()
        for (id, value) in categories.entries {
            guard let g = ctx.groupOf[id], !g.isEmpty else { continue }
            let key: String? = flat ? id : group == nil ? g : (g == group ? id : nil)
            if let key { out.add(key, value) }
        }
        return out
    }

    private static func barRows(_ rows: [(key: String, label: String, value: Int64)], colors: (String) -> Int?, total: Int64?,
                                _ ctx: ReportBudget, drill: Bool) -> [ReportBarRow] {
        let most = Swift.max(1, rows.map(\.value).max() ?? 1)
        return rows.map { row in
            ReportBarRow(key: row.key, label: row.label, valueText: ctx.money(row.value), detail: total.map { share(row.value, $0) },
                         color: colors(row.key), fraction: Double(Swift.max(0, row.value)) / Double(most), drill: drill)
        }
    }

    /// A category's tint of its group's colour on the ring of every category: 0 is the colour
    /// itself, above it mixed toward white, below toward black. Down the group's order they
    /// alternate lighter and darker, spread evenly over the group, so neighbours never look alike,
    /// every one is drawn solid, and a category keeps its tint from one period to the next.
    static func categoryTint(_ place: Int, count: Int) -> Double {
        guard place > 0, count > 1 else { return 0 }
        let step = Double((place + 1) / 2)
        return place % 2 == 1 ? 0.4 * step / Double(count / 2) : -0.3 * step / Double((count - 1) / 2)
    }

    /// Where spending went, every category on one ring: the groups in the budget's order, each
    /// group's categories largest first and in tints of the group's colour, so the ring still reads
    /// by group. The list under it ranks the categories, each with its group.
    static func flatCategoryView(_ data: ReportData, _ ctx: ReportBudget, today: String) -> ReportCategoryModel {
        let totals = totalsBy(data.categories, ctx, group: nil, flat: true)
        struct Row { var key: String; var label: String; var group: String; var value: Int64; var color: Int; var tint: Double }
        var ringed: [Row] = []
        for group in ctx.spendingGroups {
            // Each category keeps its place in the group, and its tint, from one period to the next.
            let order = groupOrder(ctx, group: group, reported: totals.keys)
            for (place, id) in order.enumerated() {
                guard let value = totals[id], value != 0 else { continue }
                ringed.append(Row(key: id, label: ctx.nameOf[id] ?? id, group: group, value: value, color: ctx.colorOf(group),
                                  tint: categoryTint(place, count: order.count)))
            }
        }
        let rows = ringed.reportSorted(descending: { $0.value })
        let total = rows.map(\.value).reportSum
        let most = Swift.max(1, rows.map(\.value).max() ?? 1)
        let top = rows.first
        let tiles = [
            ReportTile(label: String(localized: "Spending"), value: ctx.money(total), note: spanNote(data)),
            averageTile(data, ctx, total: total, today: today),
            ReportTile(label: String(localized: "Biggest category"), value: top?.label ?? "—",
                       note: top.map { "\(ctx.money($0.value)) · \(share($0.value, total))" }),
            ReportTile(label: String(localized: "Categories with spending"), value: "\(rows.filter { $0.value > 0 }.count)"),
        ]
        let help = String(localized: "Select a category to see its transactions.") + " "
            + String(localized: "Refunds reduce spending, so a category can be negative. The ring shows only groups or categories with net spending; the total and list include refunds.")
        return ReportCategoryModel(
            group: nil, flat: true, tiles: tiles,
            slices: ringed.filter { $0.value > 0 }.map {
                ReportSlice(key: $0.key, label: $0.label, value: $0.value, valueText: ctx.money($0.value), color: $0.color, tint: $0.tint)
            },
            centerValue: ctx.money(total), centerLabel: String(localized: "Spent"),
            rows: rows.map {
                ReportBarRow(key: $0.key, label: $0.label, valueText: ctx.money($0.value), detail: share($0.value, total), color: $0.color,
                             fraction: Double(Swift.max(0, $0.value)) / Double(most), drill: true, note: $0.group, tint: $0.tint)
            },
            help: help,
            changes: data.months.count >= 2 ? changesView(data, ctx, group: nil, flat: true, todayMonth: String(today.prefix(7))) : nil)
    }

    /// How many months the total is over; one month says nothing, its name being over the report.
    private static func spanNote(_ data: ReportData) -> String? {
        data.months.count == 1 ? nil : String(localized: "over \(Swift.max(1, data.months.count)) months", locale: .app)
    }

    /// Beside the total: a longer period's monthly average, or one month's average a day (this
    /// month's, over the days so far).
    private static func averageTile(_ data: ReportData, _ ctx: ReportBudget, total: Int64, today: String) -> ReportTile {
        if data.months.count == 1, let month = data.months.first?.month {
            return ReportTile(label: String(localized: "Average a day"), value: ctx.money(roundDiv(total, daysSoFar(month, today: today))))
        }
        return ReportTile(label: String(localized: "Monthly average"), value: ctx.money(roundDiv(total, Swift.max(1, data.months.count))))
    }

    /// Where spending went, by group or by category within one group, with the last month against the average.
    /// A group's categories in the budget's order, then any the report has that the budget doesn't
    /// list (such as spending with no category).
    private static func groupOrder(_ ctx: ReportBudget, group: String, reported: [String]) -> [String] {
        var order: [String] = []
        var seen = Set<String>()
        for category in ctx.categories where category.group == group && !category.payment && seen.insert(category.id).inserted { order.append(category.id) }
        for id in reported where ctx.groupOf[id] == group && seen.insert(id).inserted { order.append(id) }
        return order
    }

    static func categoryView(_ data: ReportData, _ ctx: ReportBudget, group: String?, today: String) -> ReportCategoryModel {
        let order = group.map { groupOrder(ctx, group: $0, reported: data.categories.keys) } ?? []
        var rank: [String: Int] = [:]
        for (index, id) in order.enumerated() { rank[id] = index }
        func categoryColor(_ id: String) -> Int {
            if let index = rank[id], index <= 6 { return index }
            return ReportColors.other
        }
        let totals = totalsBy(data.categories, ctx, group: group)
        struct Row { var key: String; var label: String; var value: Int64; var color: Int }
        let keys = group != nil ? totals.keys : ctx.spendingGroups
        let rows = keys.map { key in
            Row(key: key, label: group != nil ? (ctx.nameOf[key] ?? key) : key, value: totals[key] ?? 0,
                color: group != nil ? categoryColor(key) : ctx.colorOf(key))
        }.filter { $0.value != 0 }.reportSorted(descending: { $0.value })
        let total = rows.map(\.value).reportSum
        let other = rows.filter { $0.color == ReportColors.other && $0.value > 0 }
        // The ring keeps the budget's order, so each slice stays in its place from one period to the next; the list ranks them.
        let ringOrder = group != nil ? order : ctx.spendingGroups
        var slices = rows.filter { $0.color != ReportColors.other && $0.value > 0 }
            .sorted { (ringOrder.firstIndex(of: $0.key) ?? .max) < (ringOrder.firstIndex(of: $1.key) ?? .max) }
            .map { ReportSlice(key: $0.key, label: $0.label, value: $0.value, valueText: ctx.money($0.value), color: $0.color) }
        if !other.isEmpty {
            let sum = other.map(\.value).reportSum
            slices.append(ReportSlice(key: "__other", label: String(localized: "Other"), value: sum, valueText: ctx.money(sum), color: ReportColors.other))
        }
        let top = rows.first
        let allShare = share(total, data.spending)
        let tiles = [
            ReportTile(label: group.map { String(localized: "Spent in \($0)") } ?? String(localized: "Spending"), value: ctx.money(total),
                       note: group != nil ? String(localized: "\(allShare) of all spending") : spanNote(data)),
            averageTile(data, ctx, total: total, today: today),
            ReportTile(label: group != nil ? String(localized: "Biggest category") : String(localized: "Biggest group"), value: top?.label ?? "—",
                       note: top.map { "\(ctx.money($0.value)) · \(share($0.value, total))" }),
            ReportTile(label: group != nil ? String(localized: "Categories with spending") : String(localized: "Groups with spending"),
                       value: "\(rows.filter { $0.value > 0 }.count)"),
        ]
        var colors: [String: Int] = [:]
        for row in rows { colors[row.key] = row.color }
        let select = group != nil ? String(localized: "Select a category to see its transactions.") : String(localized: "Select a group to see its categories.")
        let help = select + " " + String(localized: "Refunds reduce spending, so a category can be negative. The ring shows only groups or categories with net spending; the total and list include refunds.")
        return ReportCategoryModel(
            group: group, tiles: tiles, slices: slices, centerValue: ctx.money(total), centerLabel: group ?? String(localized: "Spent"),
            rows: barRows(rows.map { ($0.key, $0.label, $0.value) }, colors: { colors[$0] }, total: total, ctx, drill: true), help: help,
            changes: data.months.count >= 2 ? changesView(data, ctx, group: group, todayMonth: String(today.prefix(7))) : nil)
    }

    /// The last month of the range against the average of the months before it.
    static func changesView(_ data: ReportData, _ ctx: ReportBudget, group: String?, flat: Bool = false, todayMonth: String) -> ReportChanges {
        let all = data.months
        let months = all.last?.month == todayMonth && all.count > 2 ? Array(all.dropLast()) : all
        guard let last = months.last else { return ReportChanges(title: "", aside: "", rows: [], legend: []) }
        let earlier = months.dropLast()
        let now = totalsBy(last.categories, ctx, group: group, flat: flat)
        var average: [String: Double] = [:]
        var averageKeys: [String] = []
        for month in earlier {
            for (key, value) in totalsBy(month.categories, ctx, group: group, flat: flat).entries {
                if average[key] == nil { averageKeys.append(key) }
                average[key, default: 0] += Double(value) / Double(earlier.count)
            }
        }
        var keys = now.keys
        for key in averageKeys where !now.contains(key) { keys.append(key) }
        struct Row { var key: String; var label: String; var value: Int64; var detail: String }
        let rows = keys.map { key -> Row in
            let avg = average[key] ?? 0
            let averageText = ctx.money(jround(avg))
            return Row(key: key, label: group != nil || flat ? (ctx.nameOf[key] ?? key) : key, value: jround(Double(now[key] ?? 0) - avg),
                       detail: String(localized: "avg \(averageText)"))
        }.filter { $0.value != 0 }.reportSorted(descending: { $0.value.magnitude }).prefix(10)
        let most = Swift.max(1, rows.map { Int64(clamping: $0.value.magnitude) }.max() ?? 1)
        let partial = last.month == todayMonth
        let name = monthName(last.month)
        let earlierCount = earlier.count
        return ReportChanges(
            title: partial ? String(localized: "\(name) so far against your average") : String(localized: "\(name) against your average"),
            aside: String(localized: "the \(earlierCount)-month average before it", locale: .app),
            rows: rows.map {
                ReportDivRow(key: $0.key, label: $0.label, valueText: ctx.signed($0.value), detail: $0.detail,
                             fraction: Double($0.value) / Double(most),
                             color: $0.value > 0 ? ReportColors.divergingNegative : ReportColors.divergingPositive)
            },
            legend: [ReportLegendItem(label: String(localized: "Spent less than average"), color: ReportColors.divergingPositive),
                     ReportLegendItem(label: String(localized: "Spent more than average"), color: ReportColors.divergingNegative)])
    }

    /// The payees big enough to read as tiles (at least 1.5% of the set, 8 to 14 of them) and the
    /// rest, which share one "others" line. A single leftover payee keeps its own tile.
    static func foldPayees<T>(_ list: [T], amount: (T) -> Int64) -> (big: [T], rest: [T]) {
        let total = Double(list.map(amount).reportSum)
        var n = 0
        while n < list.count && n < 14 && (n < 8 || Double(amount(list[n])) / total >= 0.015) { n += 1 }
        return list.count - n <= 1 ? (list, []) : (Array(list.prefix(n)), Array(list.dropFirst(n)))
    }

    static func payeeView(_ data: ReportData, _ ctx: ReportBudget) -> ReportPayeeModel {
        let all = data.payees
        let total = all.map(\.amount).reportSum
        let count = data.transactionCount ?? all.map(\.count).reportSum
        let positive = all.filter { $0.amount > 0 }
        let positiveTotal = positive.map(\.amount).reportSum
        let refunds = -all.filter { $0.amount < 0 }.map(\.amount).reportSum
        let top = positive.first
        let (big, rest) = foldPayees(positive) { $0.amount }
        let restTotal = rest.map(\.amount).reportSum
        func average(_ p: ReportPayeeSpend) -> String {
            let amount = ctx.money(rounding: Double(p.amount) / Double(Swift.max(1, p.count)))
            return String(localized: "avg \(amount)")
        }
        func transactions(_ count: Int64) -> String { String(localized: "\(count) transactions", locale: .app) }
        func shown(_ part: Int64) -> String {
            let percent = share(part, positiveTotal)
            return String(localized: "\(percent) of spending shown")
        }
        let noPayee = String(localized: "No payee")
        let levels = heatLevels(big.map(\.amount))
        func groupOf(_ p: ReportPayeeSpend) -> String? { p.category.flatMap { ctx.groupOf[$0] }.flatMap { $0.isEmpty ? nil : $0 } }
        let groups = Set(big.compactMap(groupOf))
        let tiles = [
            ReportTile(label: String(localized: "Spending"), value: ctx.money(total), note: String(localized: "at \(all.count) payees", locale: .app)),
            ReportTile(label: String(localized: "Top payee"), value: top.map { $0.name.isEmpty ? noPayee : $0.name } ?? "—",
                       note: top.map { "\(ctx.money($0.amount)) · \(shown($0.amount))" }),
            ReportTile(label: String(localized: "Average per transaction"), value: count != 0 ? ctx.money(rounding: Double(total) / Double(count)) : "—",
                       note: transactions(count)),
            ReportTile(label: String(localized: "Top 5 payees"), value: share(positive.prefix(5).map(\.amount).reportSum, positiveTotal),
                       note: String(localized: "of spending shown")),
        ]
        let map = big.map { p in
            ReportTreemapItem(key: p.name, label: p.name.isEmpty ? noPayee : p.name, value: p.amount, valueText: ctx.money(p.amount),
                              detail: shown(p.amount), more: "\(transactions(p.count)) · \(average(p))", level: levels.level(p.amount),
                              color: groupOf(p).map(ctx.colorOf) ?? ReportColors.other)
        }
        let rows = all.map { p in
            ReportPayeeRow(key: p.name, name: p.name, label: p.name.isEmpty ? noPayee : p.name, amountText: ctx.money(p.amount),
                           detail: "\(share(p.amount, total)) · \(transactions(p.count)) · \(average(p))")
        }
        let tilesNote = String(localized: "Bigger tiles, more spent")
        let help = String(localized: "Tap a payee for its figures, and again for its transactions. Tiles show payees with net spending, in the colour of the group most of it went to; the total and table include refunds.")
        let refundsText = ctx.money(refunds)
        let morePayees = String(localized: "\(rest.count) more payees", locale: .app)
        return ReportPayeeModel(
            tiles: tiles, title: rest.isEmpty ? String(localized: "Where your money goes") : String(localized: "Top \(big.count) payees", locale: .app),
            aside: rest.isEmpty ? tilesNote : "\(shown(positiveTotal &- restTotal)) · \(tilesNote)",
            map: map,
            help: help + (refunds > 0 ? " " + String(localized: "Net refunds of \(refundsText) at other payees reduce the total.") : ""),
            more: rest.isEmpty ? nil : "\(morePayees) · \(ctx.money(restTotal))",
            rows: rows,
            legend: ctx.spendingGroups.filter(groups.contains).map { ReportLegendItem(label: $0, color: ctx.colorOf($0)) })
    }

    /// The trend tile: the later half of the months against the earlier half.
    static func trendTile(_ totals: [Int64]) -> ReportTile {
        let half = totals.count / 2
        let recent = half > 0 ? Double(totals.suffix(half).reportSum) / Double(half) : 0
        let before = half > 0 ? Double(totals.prefix(half).reportSum) / Double(half) : 0
        let known = half > 0 && before != 0
        return ReportTile(label: String(localized: "Trend"),
                          value: known ? AppLanguage.leftToRight("\(recent >= before ? "+" : "")\(fixed((recent - before) / before * 100, 0))%") : "—",
                          note: half > 0 ? String(localized: "last \(half) months against the \(half) before", locale: .app)
                              : String(localized: "needs two months or more"),
                          tone: known ? (recent > before ? .negative : .positive) : .none)
    }

    static func overTimeView(_ data: ReportData, _ ctx: ReportBudget, byGroup: Bool) -> ReportOverTimeModel {
        let keys = data.months.map(\.month)
        var series: [ReportColumnSeries] = []
        for group in ctx.spendingGroups {
            let color = ctx.colorOf(group)
            let label = color == ReportColors.other ? String(localized: "Other") : group
            let values = data.months.map { m in Double(m.categories.entries.filter { ctx.groupOf[$0.key] == group }.map(\.value).reportSum) }
            if let existing = series.firstIndex(where: { $0.label == label }) {
                series[existing].values = zip(series[existing].values, values).map { $0 + $1 }
            } else {
                series.append(ReportColumnSeries(key: group, label: label, color: color, values: values))
            }
        }
        let shown = series.filter { $0.values.contains { $0 != 0 } }
        let totals = data.months.map(\.spending)
        let average = totals.isEmpty ? 0 : roundDiv(totals.reportSum, totals.count)
        let byAmount = data.months.reportSorted(descending: { $0.spending })
        // The lowest month is a finished one: the month in progress, or one still to come, would
        // win with whatever little it has so far.
        let lowest = byAmount.last { $0.month < Dates.currentMonth } ?? byAmount.last
        let chart = columnModel(label: byGroup ? String(localized: "Spending by month, stacked by category group") : String(localized: "Spending by month"),
                                keys: keys,
                                series: byGroup ? shown
                                    : [ReportColumnSeries(key: "total", label: String(localized: "Spending"), color: 0, values: totals.map { Double($0) })],
                                format: { ctx.money(rounding: $0) }, axis: moneyAxis, unit: ctx.axisUnit,
                                average: (String(localized: "Average"), Double(average)))
        var rows = data.months.enumerated().map { i, m in
            let parts = shown.filter { $0.values[i] != 0 }.map { "\($0.label) \(ctx.money(rounding: $0.values[i]))" }.joined(separator: " · ")
            return ReportFigureRow(key: m.month, title: monthName(m.month, short: true), value: ctx.money(m.spending),
                                   subtitle: byGroup && !parts.isEmpty ? parts : nil)
        }
        let averages = shown.map { s in "\(s.label) \(ctx.money(rounding: s.values.reduce(0, +) / Double(Swift.max(1, keys.count))))" }.joined(separator: " · ")
        rows.append(ReportFigureRow(key: "__average", title: String(localized: "Average"), value: ctx.money(average),
                                    subtitle: byGroup && !averages.isEmpty ? averages : nil, style: .total))
        return ReportOverTimeModel(byGroup: byGroup, tiles: [
            ReportTile(label: String(localized: "Monthly average"), value: ctx.money(average)),
            ReportTile(label: String(localized: "Highest month"), value: byAmount.first.map { ctx.money($0.spending) } ?? "—",
                       note: byAmount.first.map { monthName($0.month) }),
            ReportTile(label: String(localized: "Lowest month"), value: lowest.map { ctx.money($0.spending) } ?? "—",
                       note: lowest.map { monthName($0.month) }),
            trendTile(totals),
        ], chart: chart, legend: byGroup ? shown.map { ReportLegendItem(label: $0.label, color: $0.color) } : [], rows: rows,
           monthCategories: Dictionary(data.months.map { ($0.month, overTimeMonthCategories($0, ctx)) }, uniquingKeysWith: { first, _ in first }))
    }

    /// A month's categories on Over time, as the desktop pins them: largest first, its group beside it,
    /// its share of the month's spending (none once a refund makes the month's figures signed), each
    /// opening its transactions in that month alone.
    static func overTimeMonthCategories(_ m: ReportMonth, _ ctx: ReportBudget) -> [ReportFigureRow] {
        let picked = m.categories.entries.filter { $0.value != 0 }.reportSorted(descending: { $0.value })
        let signed = picked.contains { $0.value < 0 }
        return picked.map { id, value in
            let name = ctx.nameOf[id] ?? id
            let group = id == uncategorized ? nil : ctx.groupOf[id].flatMap { $0.isEmpty ? nil : $0 }
            let subtitle = [group, signed ? nil : share(value, m.spending)].compactMap { $0 }.joined(separator: " · ")
            return ReportFigureRow(key: id, title: name, value: ctx.money(value), subtitle: subtitle.isEmpty ? nil : subtitle,
                                   tone: value < 0 ? .positive : .none,
                                   drill: ReportDrillTarget(title: name, dimension: "category", key: id, from: firstDay(m.month), to: lastDay(m.month)))
        }
    }

    /// The months ("YYYY-MM") a category drill opened for its own dates reads (Over time's pinned month); nil for the report's.
    static func drillMonths(_ target: ReportDrillTarget) -> (from: String, to: String)? {
        guard target.dimension == "category", let from = target.from, let to = target.to else { return nil }
        return (String(from.prefix(7)), String(to.prefix(7)))
    }

    /// Every day of the range up to today. Of more than 3,700 (about ten years) it is the latest
    /// that are kept: the calendar opens on the last month, and the days nearest today are the
    /// ones looked at.
    static func calendarDays(from: String, to: String, today: String) -> [String] {
        guard dayParts(firstDay(from)) != nil, dayParts(lastDay(to)) != nil else { return [] }
        let limit = 3700
        let end = Swift.min(lastDay(to), today)
        return days(from: Swift.max(firstDay(from), day(end, back: limit - 1)), through: end, limit: limit)
    }

    /// Average spending on each weekday, starting from the week's first day.
    static func weekdayAverages(_ days: [String], _ values: ReportAmounts, weekStart: Int) -> [Int64] {
        var totals = [Int64](repeating: 0, count: 7)
        var counts = [Int](repeating: 0, count: 7)
        for day in days {
            let weekday = jsWeekday(day)
            totals[weekday] = totals[weekday] &+ (values[day] ?? 0)
            counts[weekday] += 1
        }
        return (0..<7).map { i in
            let weekday = (i + weekStart) % 7
            return counts[weekday] > 0 ? roundDiv(totals[weekday], counts[weekday]) : 0
        }
    }

    static func calendarView(_ data: ReportData, _ ctx: ReportBudget, _ scope: ReportScope) -> ReportCalendarModel {
        let values = data.days
        let days = calendarDays(from: scope.from, to: scope.to, today: scope.today)
        func spentOn(_ day: String) -> Int64 { values[day] ?? 0 }
        let spent = days.filter { spentOn($0) > 0 }
        let busiest = spent.reportSorted(descending: spentOn)
        let weekdays = (0..<7).map { ($0 + scope.weekStart) % 7 }
        let byWeekday = weekdayAverages(days, values, weekStart: scope.weekStart)
        let top = byWeekday.firstIndex(of: byWeekday.max() ?? 0) ?? 0
        func dayTitle(_ day: String) -> String { "\(weekdayName(jsWeekday(day))) \(Money.date(day))" }
        let noSpend = days.count - spent.count
        let ofDays = String(localized: "of \(days.count) days", locale: .app)
        let topAverage = ctx.money(byWeekday[top])
        let tiles = [
            ReportTile(label: String(localized: "Average a day"), value: days.isEmpty ? "—" : ctx.money(roundDiv(days.map(spentOn).reportSum, days.count))),
            ReportTile(label: String(localized: "No-spend days"), value: "\(noSpend)", note: "\(ofDays) · \(share(Int64(noSpend), Int64(days.count)))"),
            ReportTile(label: String(localized: "Biggest day"), value: busiest.first.map { ctx.money(spentOn($0)) } ?? "—", note: busiest.first.map { Money.date($0) }),
            ReportTile(label: String(localized: "Busiest weekday"), value: spent.isEmpty ? "—" : weekdayName(weekdays[top]),
                       note: spent.isEmpty ? nil : String(localized: "\(topAverage) on average")),
        ]
        var heat: ReportHeatModel?
        if let first = days.first {
            let scale = heatLevels(days.map(spentOn))
            let lead = (jsWeekday(first) - scope.weekStart + 7) % 7
            var months: [ReportHeatMonth] = []
            for (index, day) in days.enumerated() where index == 0 || day.hasSuffix("-01") {
                months.append(ReportHeatMonth(index: index, text: monthAbbrev(day)))
            }
            heat = ReportHeatModel(days: days, levels: days.map { scale.level(spentOn($0)) }, lead: lead,
                                   weeks: Int((Double(days.count + lead) / 7).rounded(.up)), months: months,
                                   weekdayLabels: [1, 3, 5].map { weekdayName(($0 + scope.weekStart) % 7, short: true) },
                                   titles: days.map(dayTitle), amounts: days.map { ctx.money(spentOn($0)) }, spent: days.map { spentOn($0) > 0 })
        }
        let weekdayChart = columnModel(label: String(localized: "Average spending on each day of the week"), keys: weekdays.map(String.init),
                                       series: [ReportColumnSeries(key: "avg", label: String(localized: "Average"), color: 0, values: byWeekday.map { Double($0) })],
                                       format: { ctx.money(rounding: $0) }, axis: moneyAxis, unit: ctx.axisUnit,
                                       xTick: { key, _ in plainTick(weekdayName(Int(key) ?? 0, short: true)) }, title: { weekdayName(Int($0) ?? 0) })
        let biggest = busiest.prefix(10).map { day in
            ReportFigureRow(key: day, title: Money.date(day), value: ctx.money(spentOn(day)), subtitle: weekdayName(jsWeekday(day), short: true),
                            drill: ReportDrillTarget(title: dayTitle(day), dimension: "day", key: day, from: day, to: day))
        }
        return ReportCalendarModel(tiles: tiles, heat: heat, weekdays: weekdayChart, biggest: biggest)
    }

    /// Income against spending, the surplus and its rate, month by month.
    static func incomeExpenseView(_ data: ReportData, _ ctx: ReportBudget, someCategories: Bool) -> ReportIncomeExpenseModel {
        let keys = data.months.map(\.month)
        let n = Swift.max(1, keys.count)
        let net = data.months.map(\.netIncome)
        let kept = data.income &- data.spending
        let rates: [Double?] = data.months.map { $0.income > 0 ? Double(jround(Double($0.netIncome) / Double($0.income) * 1000)) / 10 : nil }
        var running: Int64 = 0
        let cumulative = net.map { value -> Int64 in
            running = running &+ value
            return running
        }
        let saved = net.filter { $0 > 0 }.count
        var best: ReportMonth?
        for month in data.months where best.map({ month.netIncome > $0.netIncome }) ?? true { best = month }
        let rateText = data.income > 0 ? AppLanguage.leftToRight("\(fixed(Double(kept) / Double(data.income) * 100, 1))%") : "—"
        let format: (Double) -> String = { ctx.money(rounding: $0) }
        let percent: (Double) -> String = { AppLanguage.leftToRight("\(jsNumber($0))%") }
        func aMonth(_ amount: String) -> String { String(localized: "\(amount) a month") }
        let income = String(localized: "Income")
        let spending = String(localized: "Spending")
        let surplus = String(localized: "Budget surplus")
        let surplusRate = String(localized: "Budget surplus rate")
        var bestNote: String?
        if let best, best.netIncome > 0 {
            let name = monthName(best.month)
            bestNote = String(localized: "best: \(name)")
        }
        let tiles = [
            ReportTile(label: income, value: ctx.money(data.income), note: aMonth(ctx.money(roundDiv(data.income, n)))),
            ReportTile(label: spending, value: ctx.money(data.spending), note: aMonth(ctx.money(roundDiv(data.spending, n)))),
            ReportTile(label: surplus, value: ctx.money(kept), note: aMonth(ctx.signed(roundDiv(kept, n))), tone: kept < 0 ? .negative : .positive),
            ReportTile(label: surplusRate, value: rateText, note: String(localized: "surplus as a share of income")),
            ReportTile(label: String(localized: "Positive-surplus months"), value: String(localized: "\(saved) of \(data.months.count)", locale: .app),
                       note: bestNote),
        ]
        let help = String(localized: "Transfers to investment accounts leave budget surplus unchanged. Categorized loan payments can reduce it.") +
            (someCategories ? " " + String(localized: "Income stays included; spending reflects the chosen categories.") : "")
        let chart = columnModel(label: String(localized: "Income and spending side by side each month, with budget surplus as a line"), keys: keys, series: [
            ReportColumnSeries(key: "income", label: income, color: 0, values: data.months.map { Double($0.income) }),
            ReportColumnSeries(key: "spending", label: spending, color: 1, values: data.months.map { Double($0.spending) }),
        ], format: format, axis: moneyAxis, unit: ctx.axisUnit, grouped: true,
           line: ReportLineOverlay(label: surplus, color: ReportColors.line, values: net.map { Double($0) }))
        let legend = [ReportLegendItem(label: income, color: 0), ReportLegendItem(label: spending, color: 1),
                      ReportLegendItem(label: surplus, color: ReportColors.line, line: true)]
        let rate = linesModel(label: String(localized: "Budget surplus each month, as a percentage of income"), keys: keys,
                              series: [ReportLineSeries(key: "rate", label: surplusRate, color: 0, values: rates)],
                              format: percent, axis: percent, unit: nil)
        let cumulativeChart = linesModel(label: String(localized: "Budget surplus added up month by month"), keys: keys,
                                         series: [ReportLineSeries(key: "surplus", label: String(localized: "Cumulative budget surplus"), color: 2,
                                                                   values: cumulative.map { Double($0) })],
                                         format: format, axis: moneyAxis, unit: ctx.axisUnit)
        func totalRow(_ key: String, _ title: String, _ values: [Int64], _ style: ReportRowStyle, expand: String? = nil, tone: Bool = false) -> ReportFigureRow {
            let sum = values.reportSum
            let average = ctx.money(roundDiv(sum, n))
            return ReportFigureRow(key: key, title: title, value: ctx.money(sum), subtitle: String(localized: "avg \(average) a month"),
                                   tone: tone && sum < 0 ? .negative : .none, style: style, expand: expand)
        }
        let sources = data.incomeSources.entries.reportSorted(descending: { $0.value })
        struct GroupRow { var name: String; var values: [Int64]; var categories: [(id: String, values: [Int64])] }
        let groupRows = ctx.spendingGroups.map { group -> GroupRow in
            let ids = data.categories.keys.filter { ctx.groupOf[$0] == group }
            let values = data.months.map { m in ids.map { m.categories[$0] ?? 0 }.reportSum }
            let categories = ids.map { id in (id: id, values: data.months.map { $0.categories[id] ?? 0 }) }.reportSorted(descending: { $0.values.reportSum })
            return GroupRow(name: group, values: values, categories: categories)
        }.filter { $0.values.contains { $0 != 0 } }
        var table: [ReportFigureRow] = [ReportFigureRow(key: "__income", title: income, style: .section)]
        for source in sources {
            table.append(totalRow("in:\(source.key)", source.key.isEmpty ? String(localized: "No payee") : source.key,
                                  data.months.map { $0.incomeSources[source.key] ?? 0 }, .plain))
        }
        table.append(totalRow("__totalIncome", String(localized: "Total income"), data.months.map(\.income), .total, tone: true))
        table.append(ReportFigureRow(key: "__spending", title: spending, style: .section))
        for group in groupRows { table.append(totalRow("g:\(group.name)", group.name, group.values, .group, expand: group.name)) }
        table.append(totalRow("__totalSpending", String(localized: "Total spending"), data.months.map(\.spending), .total, tone: true))
        table.append(totalRow("__surplus", surplus, net, .net, tone: true))
        table.append(ReportFigureRow(key: "__rate", title: surplusRate, value: rateText, tone: kept < 0 && data.income > 0 ? .negative : .none, style: .net))
        var children: [String: [ReportFigureRow]] = [:]
        for group in groupRows {
            children[group.name] = group.categories.map { totalRow("c:\($0.id)", ctx.nameOf[$0.id] ?? $0.id, $0.values, .child) }
        }
        let months = data.months.enumerated().map { i, m -> ReportFigureRow in
            let monthIncome = ctx.money(m.income)
            let monthSpending = ctx.money(m.spending)
            let monthRate = rates[i].map { AppLanguage.leftToRight("\(jsNumber($0))%") } ?? "—"
            return ReportFigureRow(key: m.month, title: monthName(m.month, short: true), value: ctx.money(m.netIncome),
                                   subtitle: String(localized: "Income \(monthIncome) · Spending \(monthSpending) · Rate \(monthRate)"),
                                   tone: m.netIncome < 0 ? .negative : .none)
        }
        return ReportIncomeExpenseModel(tiles: tiles, help: help, chart: chart, legend: legend, rate: rate, cumulative: cumulativeChart,
                                        table: table, children: children, months: months)
    }

    /// Where income comes from: sources ranked, as a whole and month by month.
    static func incomeView(_ data: ReportData, _ ctx: ReportBudget) -> ReportIncomeModel {
        let n = Swift.max(1, data.months.count)
        let noPayee = String(localized: "No payee")
        let all = data.incomeSources.entries.map { (key: $0.key, label: $0.key.isEmpty ? noPayee : $0.key, value: $0.value) }
        let positive = all.filter { $0.value > 0 }.reportSorted(descending: { $0.value })
        let negative = all.filter { $0.value < 0 }.reportSorted(ascending: { $0.value })
        let coloured = positive.enumerated().map { i, s in
            ReportSlice(key: s.key, label: s.label, value: s.value, valueText: ctx.money(s.value), color: i < 7 ? i : ReportColors.other)
        }
        let rest = coloured.dropFirst(7)
        let restTotal = rest.map(\.value).reportSum
        let folded = rest.isEmpty ? coloured : Array(coloured.prefix(7)) + [
            ReportSlice(key: "__other", label: String(localized: "Other sources"), value: restTotal, valueText: ctx.money(restTotal), color: ReportColors.other),
        ]
        let total = positive.map(\.value).reportSum
        let topKeys = Set(coloured.prefix(7).map(\.key))
        let series = folded.map { slice in
            ReportColumnSeries(key: slice.key, label: slice.label, color: slice.color, values: data.months.map { m in
                slice.key == "__other"
                    ? Double(m.incomeSources.entries.filter { !topKeys.contains($0.key) && $0.value > 0 }.map(\.value).reportSum)
                    : Double(Swift.max(0, m.incomeSources[slice.key] ?? 0))
            })
        }
        let top = positive.first
        let taken = -negative.map(\.value).reportSum
        let takenText = ctx.money(taken)
        let withIncome = data.months.filter { $0.income > 0 }.count
        let tiles = [
            ReportTile(label: String(localized: "Income"), value: ctx.money(data.income),
                       note: negative.isEmpty ? String(localized: "from \(positive.count) sources", locale: .app) : String(localized: "after \(takenText) taken out")),
            ReportTile(label: String(localized: "Monthly average"), value: ctx.money(roundDiv(data.income, n))),
            ReportTile(label: String(localized: "Largest source"), value: top?.label ?? "—", note: top.map { "\(ctx.money($0.value)) · \(share($0.value, total))" }),
            ReportTile(label: String(localized: "Months with income"), value: String(localized: "\(withIncome) of \(data.months.count)", locale: .app)),
        ]
        let most = Swift.max(1, coloured.map(\.value).max() ?? 1)
        let bars = coloured.map {
            ReportBarRow(key: $0.key, label: $0.label, valueText: ctx.money($0.value), detail: share($0.value, total), color: $0.color,
                         fraction: Double($0.value) / Double(most))
        }
        let monthly = positive.isEmpty ? nil : columnModel(label: String(localized: "Income each month, stacked by source"), keys: data.months.map(\.month),
                                                           series: series, format: { ctx.money(rounding: $0) }, axis: moneyAxis, unit: ctx.axisUnit)
        let sources = (positive + negative).map { s -> ReportFigureRow in
            let months = data.months.filter { ($0.incomeSources[s.key] ?? 0) != 0 }.count
            let average = ctx.money(roundDiv(s.value, n))
            let part = s.value > 0 ? share(s.value, total) : "—"
            return ReportFigureRow(key: "s:\(s.key)", title: s.label, value: ctx.money(s.value),
                                   subtitle: String(localized: "Average \(average) · Share \(part) · Months \(months)", locale: .app),
                                   tone: s.value < 0 ? .negative : .none, drill: ReportDrillTarget(title: s.label, dimension: "income", key: s.key))
        }
        return ReportIncomeModel(
            tiles: tiles, slices: folded, centerValue: ctx.money(total), bars: bars,
            chartHelp: negative.isEmpty ? nil
                : String(localized: "The charts show positive source contributions. The income total and source table include amounts taken out of Unassigned."),
            monthly: monthly, legend: series.map { ReportLegendItem(label: $0.label, color: $0.color) }, sources: sources,
            sourcesHelp: negative.isEmpty ? nil
                : String(localized: "Negative sources are amounts explicitly taken from Unassigned, such as a reconciliation adjustment or a transfer to a tracking account assigned to Unassigned."))
    }

    /// Flows across the budget-account boundary, from recorded account movements. Income counts
    /// whatever the categories, as in `incomeExpenseView`.
    static func cashFlowView(_ data: ReportData, _ ctx: ReportBudget, someCategories: Bool = false) -> ReportCashFlowModel {
        let keys = data.months.map(\.month)
        let n = Swift.max(1, keys.count)
        let inflow = data.months.map(\.inflow)
        let outflow = data.months.map(\.outflow)
        let net = zip(inflow, outflow).map { $0 &- $1 }
        var running: Int64 = 0
        let cumulative = net.map { value -> Int64 in
            running = running &+ value
            return running
        }
        let totalIn = inflow.reportSum
        let totalOut = outflow.reportSum
        let format: (Double) -> String = { ctx.money(rounding: $0) }
        let moneyIn = String(localized: "Money in")
        let moneyOut = String(localized: "Money out")
        let netFlow = String(localized: "Net flow")
        let chart = columnModel(label: String(localized: "Money into budget accounts above the line, money out below, with the net as a line"), keys: keys, series: [
            ReportColumnSeries(key: "in", label: moneyIn, color: 0, values: inflow.map { Double($0) }),
            ReportColumnSeries(key: "out", label: moneyOut, color: 1, values: outflow.map { -Double($0) }),
        ], format: format, axis: moneyAxis, unit: ctx.axisUnit, line: ReportLineOverlay(label: netFlow, color: ReportColors.line, values: net.map { Double($0) }))
        var months = keys.enumerated().map { i, m -> ReportFigureRow in
            let monthIn = ctx.money(inflow[i])
            let monthOut = ctx.money(outflow[i])
            let runningTotal = ctx.money(cumulative[i])
            return ReportFigureRow(key: m, title: monthName(m, short: true), value: ctx.money(net[i]),
                                   subtitle: String(localized: "In \(monthIn) · Out \(monthOut) · Running total \(runningTotal)"),
                                   tone: net[i] < 0 ? .negative : .none)
        }
        let averageIn = ctx.money(roundDiv(totalIn, n))
        let averageOut = ctx.money(roundDiv(totalOut, n))
        months.append(ReportFigureRow(key: "__average", title: String(localized: "Average"), value: ctx.money(roundDiv(totalIn &- totalOut, n)),
                                      subtitle: String(localized: "In \(averageIn) · Out \(averageOut)"), style: .total))
        let blackMonths = net.filter { $0 > 0 }.count
        return ReportCashFlowModel(tiles: [
            ReportTile(label: moneyIn, value: ctx.money(totalIn), note: String(localized: "\(averageIn) a month")),
            ReportTile(label: moneyOut, value: ctx.money(totalOut), note: String(localized: "\(averageOut) a month")),
            ReportTile(label: netFlow, value: ctx.money(totalIn &- totalOut), tone: totalIn &- totalOut < 0 ? .negative : .positive),
            ReportTile(label: String(localized: "Months in the black"), value: String(localized: "\(blackMonths) of \(keys.count)", locale: .app)),
        ], chart: chart, legend: [ReportLegendItem(label: moneyIn, color: 0), ReportLegendItem(label: moneyOut, color: 1),
                                  ReportLegendItem(label: netFlow, color: ReportColors.line, line: true)],
           running: linesModel(label: String(localized: "Net flow added up month by month"), keys: keys,
                               series: [ReportLineSeries(key: "running", label: String(localized: "Running total"), color: 2, values: cumulative.map { Double($0) })],
                               format: format, axis: moneyAxis, unit: ctx.axisUnit),
           months: months,
           help: String(localized: "Account movements across your budget boundary, including credit-card purchases and transfers to tracking accounts. Card payments, other transfers between budget accounts and starting balances are excluded. Split inflows and outflows may be netted; these are account movements rather than gross category splits.") +
            (someCategories ? " " + String(localized: "Income stays included; spending reflects the chosen categories.") : ""))
    }

    /// "1,000.00 → 1,250.00": a balance then and now (the arrow points the reading way in Arabic).
    static func fromTo(_ start: String, _ end: String) -> String { String(localized: "\(start) → \(end)") }

    /// Net worth before the range starts, from the balances just before it.
    static func openingNetWorth(_ data: ReportData, _ accounts: [ReportAccount]) -> Int64 {
        guard let opening = data.openingAccounts else { return data.months.first?.netWorth ?? 0 }
        return accounts.filter { $0.inNetWorth && opening.contains($0.id) }.map { opening[$0.id] ?? 0 }.reportSum
    }

    static func netWorthView(_ data: ReportData, _ ctx: ReportBudget, accounts: Set<String>, portfolio: Portfolio? = nil) -> ReportNetWorthModel {
        let keys = data.months.map(\.month)
        let first = data.months[0]
        let last = data.months[data.months.count - 1]
        let shownAccounts = ctx.accounts.filter { chosen(accounts, $0.id) }
        let opening = openingNetWorth(data, shownAccounts)
        let change = last.netWorth &- opening
        let monthly = data.months.enumerated().map { i, m in m.netWorth &- (i > 0 ? data.months[i - 1].netWorth : opening) }
        let format: (Double) -> String = { ctx.money(rounding: $0) }
        let startDate = Money.date(firstDay(first.month))
        let endDate = Money.date(lastDay(last.month))
        let netWorth = String(localized: "Net worth")
        let assets = String(localized: "Assets")
        let debts = String(localized: "Debts")
        let grew = String(localized: "Grew")
        let shrank = String(localized: "Shrank")
        var rows = shownAccounts.map { a -> ReportFigureRow in
            let start = data.openingAccounts?[a.id] ?? first.accounts[a.id] ?? 0
            let end = last.accounts[a.id] ?? 0
            let title = a.name + (a.archived ? " · " + String(localized: "closed") : "") + (a.inNetWorth ? "" : " · " + String(localized: "not in net worth"))
            return ReportFigureRow(key: a.id, title: title, value: ctx.money(end &- start), subtitle: fromTo(ctx.money(start), ctx.money(end)),
                                   tone: end &- start < 0 ? .negative : .none)
        }
        rows.append(ReportFigureRow(key: "__networth", title: netWorth, value: ctx.money(change),
                                    subtitle: fromTo(ctx.money(opening), ctx.money(last.netWorth)), style: .total))
        let percent = opening > 0 ? " · " + AppLanguage.leftToRight("\(change >= 0 ? "+" : "")\(fixed(Double(change) / Double(opening) * 100, 1))%") : ""
        let lastName = monthName(last.month)
        let firstName = monthName(first.month)
        let debtShare = share(last.debt, last.assets)
        var tiles = [
            ReportTile(label: netWorth, value: ctx.money(last.netWorth), note: String(localized: "end of \(lastName)")),
            ReportTile(label: String(localized: "Change"), value: ctx.signed(change), note: String(localized: "since \(firstName) began") + percent,
                       tone: change < 0 ? .negative : .positive),
            ReportTile(label: assets, value: ctx.money(last.assets)),
            ReportTile(label: debts, value: ctx.money(last.debt), note: last.assets > 0 ? String(localized: "\(debtShare) of assets") : nil),
        ]
        // Where a month has a market figure, each month's change is what markets did and everything
        // else (saving, debt paid down, revalued assets): the two add up to the change.
        let markets = data.months.map(\.market)
        let others = zip(monthly, markets).map { $0 &- $1 }
        let changeSeries: [ReportColumnSeries]
        let changeLegend: [ReportLegendItem]
        if markets.contains(where: { $0 != 0 }) {
            let marketsLabel = String(localized: "Markets")
            let othersLabel = String(localized: "Everything else")
            let fromMarkets = markets.reportSum
            var note: String?
            if fromMarkets != 0 && change != 0 && (fromMarkets < 0) == (change < 0) {
                let part = AppLanguage.leftToRight("\(fixed(Double(fromMarkets) / Double(change) * 100, 1))%")
                note = String(localized: "\(part) of the change")
            }
            tiles.append(ReportTile(label: String(localized: "From markets"), value: ctx.signed(fromMarkets), note: note,
                                    tone: fromMarkets > 0 ? .positive : fromMarkets < 0 ? .negative : .none))
            changeSeries = [
                ReportColumnSeries(key: "markets", label: marketsLabel, color: 3, values: markets.map { Double($0) }),
                ReportColumnSeries(key: "others", label: othersLabel, color: 0, values: others.map { Double($0) }),
            ]
            changeLegend = [ReportLegendItem(label: marketsLabel, color: 3), ReportLegendItem(label: othersLabel, color: 0)]
        } else {
            changeSeries = [
                ReportColumnSeries(key: "up", label: grew, color: ReportColors.divergingPositive, values: monthly.map { Double(Swift.max(0, $0)) }),
                ReportColumnSeries(key: "down", label: shrank, color: ReportColors.divergingNegative, values: monthly.map { Double(Swift.min(0, $0)) }),
            ]
            changeLegend = [ReportLegendItem(label: grew, color: ReportColors.divergingPositive),
                            ReportLegendItem(label: shrank, color: ReportColors.divergingNegative)]
        }
        var result = ReportNetWorthModel(tiles: tiles, chart: columnModel(label: String(localized: "Assets and debts by month with net worth"), keys: keys, series: [
            ReportColumnSeries(key: "assets", label: assets, color: 0, values: data.months.map { Double($0.assets) }),
            ReportColumnSeries(key: "debts", label: debts, color: 1, values: data.months.map { -Double($0.debt) }),
        ], format: format, axis: moneyAxis, unit: ctx.axisUnit, line: ReportLineOverlay(label: netWorth, color: ReportColors.line, values: data.months.map { Double($0.netWorth) })),
           legend: [ReportLegendItem(label: assets, color: 0), ReportLegendItem(label: debts, color: 1),
                    ReportLegendItem(label: netWorth, color: ReportColors.line, line: true)],
           change: columnModel(label: String(localized: "How much net worth grew or shrank each month"), keys: keys, series: changeSeries,
                               format: format, axis: moneyAxis, unit: ctx.axisUnit),
           changeLegend: changeLegend,
           dates: String(localized: "Balances on \(startDate) and \(endDate)"), accounts: rows)
        // Each month as amounts alone: only the month pinned is worded, when it is pinned.
        result.currency = ctx.currency
        for (index, month) in data.months.enumerated() {
            let previous = index == 0 ? data.openingAccounts ?? first.accounts : data.months[index - 1].accounts
            result.months[month.month] = ReportNetWorthMonth(start: month.netWorth &- monthly[index], market: month.market, rest: others[index],
                                                             end: month.netWorth, from: shownAccounts.map { previous[$0.id] ?? 0 },
                                                             to: shownAccounts.map { month.accounts[$0.id] ?? 0 })
        }
        // Performance is worked out when its link is opened, for the accounts these figures count.
        if let portfolio, !portfolio.months.isEmpty, !portfolio.accounts.isEmpty, let from = keys.first, let to = keys.last {
            result.performance = ReportPerformanceScope(from: from, to: to, accounts: performanceAccounts(portfolio))
        }
        return result
    }

    private static let inCredit = SheetSection.inCredit
    private static let overdrawn = SheetSection.overdrawn
    /// What is owned, by what the money is in: cash, each kind of holding, then the other assets by account type.
    private static let assetSections: [String] = [SheetSection.cash] + sheetKinds.map { HoldingsPage.kindName($0) }
        + [SheetSection.otherInvestments, SheetSection.property, SheetSection.vehicles, SheetSection.receivables, SheetSection.otherAssets, inCredit]
    private static let debtSections = [SheetSection.creditCards, SheetSection.linesOfCredit, SheetSection.mortgages, SheetSection.loans,
                                       SheetSection.otherDebts, overdrawn]
    private static let liquid: Set<String> = [SheetSection.cash]

    /// The balance decides the side, as it does for net worth: an overdrawn bank account is owed, a card in credit is owned.
    static func balanceSheetLines(_ data: ReportData, _ ctx: ReportBudget, accounts: Set<String>, portfolio: Portfolio? = nil) -> [ReportSheetLine] {
        guard let last = data.months.last else { return [] }
        let opening = data.openingAccounts ?? ReportAmounts()
        let selected = ctx.accounts.filter { chosen(accounts, $0.id) && last.accounts.contains($0.id) }
        let lines = selected.map { a -> ReportSheetLine in
            // What an investment account owes its broker is a debt of its own; the rest of its balance is what it holds.
            let marginStart = data.openingMargin[a.id] ?? 0
            let marginEnd = last.margin[a.id] ?? 0
            let end = (last.accounts[a.id] ?? 0) &+ marginEnd
            let start = (opening[a.id] ?? 0) &+ marginStart
            let type = a.type(end)
            let parts = portfolio?.accounts.first(where: { $0.accountId == a.id })?.endParts
            let hasShort = parts?.byKind.contains(where: { $0.value < 0 }) ?? false
            let debt = end == 0 ? isLiability(type) : (end < 0 && !hasShort)
            let section = debt == isLiability(type) ? sectionOf(type) : (debt ? overdrawn : inCredit)
            let sign: Int64 = debt ? -1 : 1
            return ReportSheetLine(account: a, section: section, debt: debt, start: start &* sign, end: end &* sign,
                                   marginStart: marginStart, marginEnd: marginEnd)
        }
        return lines.filter { $0.start != 0 || $0.end != 0 || $0.marginStart != 0 || $0.marginEnd != 0 || !$0.account.archived }
    }

    /// What is owned, by what the money is in. An account with holdings gives a line to each section
    /// it has something in (each kind it holds, its cash, the income still to be paid, and what its
    /// balance has moved since the prices), and those lines add up to its balance, so the totals stay
    /// the accounts' own. One that can't be broken down at the range's end stays whole under Other
    /// investments. A line's start is known from a snapshot of that month, or because the account
    /// held nothing then.
    ///
    /// When the range ends this month (`today`), what is held is today's: in each investment section
    /// the accounts' lines give way to the holdings themselves, merged across accounts, where they
    /// add up to the same; and the cash at a broker says what it is in, by currency, when any of it
    /// isn't in the budget's currency.
    static func balanceSheetParts(_ assets: [ReportSheetLine], portfolio: Portfolio?, today: Bool = false, currency: String = "") -> ReportSheetSplit {
        var held: [String: PortfolioAccount] = [:]
        for account in portfolio?.accounts ?? [] { held[account.accountId] = account }
        let closed = " · " + String(localized: "closed")
        // An account's parts by where they go; anything the parts leave of the balance joins what moved since the prices.
        func amounts(_ parts: PortfolioParts, balance: Int64) -> ReportAmounts {
            var out = ReportAmounts()
            for kind in parts.byKind { out.add("k:" + sectionOf(kind: kind.key), kind.value) }
            // Cash below zero is borrowed: it is owed (the account's margin line), not less cash.
            out.add("cash", Swift.max(0, parts.cash))
            out.add("accrued", parts.accrued)
            out.add("rest", parts.rest)
            let apart = balance &- out.entries.map { $0.value }.reportSum
            if apart != 0 { out.add("rest", apart) }
            return out
        }
        // Parts that name no kind, no cash and no income to come: the whole balance is in their remainder.
        func plain(_ parts: PortfolioParts) -> Bool {
            parts.cash == 0 && parts.accrued == 0 && !parts.byKind.contains(where: { $0.value != 0 })
        }
        var split = ReportSheetSplit(parts: [], noStart: [], whole: [])
        for line in assets {
            let id = line.account.id
            let name = line.account.name + (line.account.archived ? closed : "")
            guard let account = held[id] else {
                split.parts.append(ReportSheetPart(key: "a:\(id)", title: name, section: line.section, start: line.start, end: line.end, account: id))
                continue
            }
            guard let endParts = account.endParts else {
                split.whole.append(line.account.name)
                split.parts.append(ReportSheetPart(key: "a:\(id)", title: name, section: SheetSection.otherInvestments, start: line.start, end: line.end, account: id))
                continue
            }
            // An account whose value alone is known has nothing to break down: it is one line, with its own start.
            let startsPlain = account.startParts.map { plain($0) } ?? true
            if plain(endParts) && startsPlain {
                split.parts.append(ReportSheetPart(key: "a:\(id)", title: name, section: SheetSection.otherInvestments, start: line.start, end: line.end, account: id))
                continue
            }
            let ends = amounts(endParts, balance: line.end)
            var starts: ReportAmounts?
            if let startParts = account.startParts {
                starts = amounts(startParts, balance: line.start)
            } else if line.start == 0 {
                starts = ReportAmounts()
            }
            var keys = ends.keys
            for key in starts?.keys ?? [] where !keys.contains(key) { keys.append(key) }
            let accountName = line.account.name
            let pricesDate = Money.date(endParts.asOf)
            var cashLine: String?
            var added = 0
            for key in keys {
                let end = ends[key] ?? 0
                let incompatible = account.startParts.map { $0.funds != endParts.funds && $0.byKind.contains { ["Stocks", "Funds"].contains($0.key) } } ?? false
                let equity = ["Stocks","Funds"].contains { key == "k:" + sectionOf(kind: $0) }
                let start: Int64? = incompatible && equity ? nil : starts.map { $0[key] ?? 0 }
                if end == 0 && (start ?? 0) == 0 { continue }
                let section: String
                let title: String
                switch key {
                case "cash":
                    section = SheetSection.cash
                    title = String(localized: "Cash at \(accountName)")
                    if today { cashLine = cashByCurrency(account.cash, currency: currency) }
                case "accrued":
                    section = SheetSection.receivables
                    title = String(localized: "Accrued income at \(accountName)")
                case "rest":
                    section = SheetSection.otherInvestments
                    title = name + " · " + String(localized: "Since prices from \(pricesDate)")
                default:
                    section = String(key.dropFirst(2))
                    title = name
                }
                split.parts.append(ReportSheetPart(key: "a:\(id):\(key)", title: title, section: section, start: start, end: end,
                                                   line: key == "cash" ? cashLine : nil, kind: key.hasPrefix("k:"), account: id))
                added += 1
            }
            if added == 0 {
                // An account with nothing in it at either end still has its line.
                split.parts.append(ReportSheetPart(key: "a:\(id)", title: name, section: SheetSection.otherInvestments, start: line.start, end: line.end, account: id))
            } else if starts == nil {
                split.noStart.append(accountName)
            }
        }
        if today, let portfolio { split.holdings = sheetHoldings(split.parts, portfolio, names: accountNames(assets), currency: currency) }
        return split
    }

    /// Accounts' names, by id, as the statement writes them.
    private static func accountNames(_ lines: [ReportSheetLine]) -> [String: String] {
        var out: [String: String] = [:]
        for line in lines { out[line.account.id] = line.account.name }
        return out
    }

    /// The cash at a broker by currency ("796.50 USD · 1,500.00 SAR"), when any of it is in a
    /// currency other than the budget's; nil otherwise.
    static func cashByCurrency(_ cash: [PortfolioCash], currency: String) -> String? {
        guard cash.contains(where: { $0.currency.uppercased() != currency.uppercased() }) else { return nil }
        return cash.map { part in
            part.amount.map { HoldingsPage.ownText($0, code: part.currency) } ?? Money.format(part.value, currency: currency)
        }.joined(separator: " · ")
    }

    /// Today's holdings by the investment section they belong to, largest first, each under its
    /// name with its instrument, symbol, own-currency amount and (with two accounts or more holding
    /// investments) its accounts. A section has them only where every account holding them is
    /// broken down there and they add up to that section's account lines of their kinds, so the
    /// statement's figures don't move.
    private static func sheetHoldings(_ parts: [ReportSheetPart], _ portfolio: Portfolio, names: [String: String], currency: String) -> [String: [ReportSheetPart]] {
        var brokenDown = Set<String>()
        for part in parts where part.kind {
            if let account = part.account { brokenDown.insert(account) }
        }
        let several = Set(portfolio.holdings.flatMap { $0.accounts }).count > 1
        var out: [String: [ReportSheetPart]] = [:]
        for section in sheetKinds.map({ HoldingsPage.kindName($0) }) + [SheetSection.otherInvestments] {
            let lines = parts.filter { $0.kind && $0.section == section }
            if lines.isEmpty { continue }
            let holdings = portfolio.holdings.filter { holding in
                sectionOf(kind: holding.group) == section && !holding.accounts.isEmpty && holding.accounts.allSatisfy { brokenDown.contains($0) }
            }
            guard !holdings.isEmpty, holdings.map(\.value).reportSum == lines.map(\.end).reportSum else { continue }
            // A transfer between accounts can leave the pooled amount unchanged.
            if holdings.allSatisfy({ !$0.positions.isEmpty }) {
                let values = Dictionary(grouping: holdings.flatMap(\.positions), by: \.account).mapValues { $0.map(\.value).reportSum }
                guard lines.allSatisfy({ values[$0.account ?? "", default: 0] == $0.end }) else { continue }
            }
            out[section] = holdings.enumerated().map { index, holding -> ReportSheetPart in
                let title = holding.name.isEmpty ? holding.symbol : holding.name
                var said: [String] = []
                // The section already says what a holding with no kind is.
                if !unknownKind(holding.group), let what = instrumentText(holding) { said.append(what) }
                if let symbol = shownSymbol(holding.symbol, title: title) { said.append(symbol) }
                if let own = HoldingsPage.ownAmount(holding.amount, code: holding.currency, budget: currency) { said.append(own) }
                if several { said.append(nameList(holding.accounts.map { names[$0] ?? $0 })) }
                return ReportSheetPart(key: "h:\(index):\(holding.key)", title: title, section: section, start: nil, end: holding.value,
                                       line: said.isEmpty ? nil : said.joined(separator: " · "), security: holding.key)
            }
        }
        return out
    }

    /// A holding's symbol where it adds to its title, as the Holdings page shows it: not the title
    /// itself, and short enough to read (an option's code only spells its name out again at length).
    static func shownSymbol(_ symbol: String, title: String) -> String? {
        symbol.isEmpty || symbol == title || symbol.count > 12 ? nil : AppLanguage.leftToRight(symbol)
    }

    /// What a holding is: its instrument ("ETF"), else, from an older engine, its kind's singular;
    /// a holding no source gave a kind for is one of the Other investments.
    private static func instrumentText(_ holding: PortfolioHolding) -> String? {
        if unknownKind(holding.group) { return SheetSection.otherInvestments }
        if !holding.instrument.isEmpty { return HoldingsPage.instrumentName(holding.instrument) }
        return holding.one.isEmpty ? nil : HoldingsPage.kindName(holding.one)
    }

    /// A table's rows in runs: each list that folds (rows next to each other with the same `fold`), and the rows between.
    static func foldRuns(_ rows: [ReportFigureRow]) -> [ReportRowRun] {
        var out: [ReportRowRun] = []
        for row in rows {
            if let last = out.last, last.rows.last?.fold == row.fold {
                out[out.count - 1].rows.append(row)
            } else {
                out.append(ReportRowRun(id: row.key, rows: [row], folds: row.fold != nil))
            }
        }
        return out
    }

    /// With the engine's investments report, what is owned is grouped by what the money is in
    /// (`balanceSheetParts`); what is owed stays by account type, and the totals are the accounts' own.
    /// When the range ends in the `current` month, the investment sections list today's holdings.
    static func balanceSheetView(_ data: ReportData, _ ctx: ReportBudget, accounts: Set<String>, portfolio: Portfolio? = nil,
                                 current: String? = Dates.currentMonth) -> ReportBalanceSheetModel {
        let first = data.months[0]
        let last = data.months[data.months.count - 1]
        let lines = balanceSheetLines(data, ctx, accounts: accounts, portfolio: portfolio)
        let counted = lines.filter(\.account.inNetWorth)
        let apart = lines.filter { !$0.account.inNetWorth }
        let assets = counted.filter { !$0.debt }
        let debts = counted.filter(\.debt)
        // Borrowed from a broker: owed by each account that owed it at either end of the range.
        let borrowed = counted.filter { $0.marginStart != 0 || $0.marginEnd != 0 }
        let totalAssets = assets.map(\.end).reportSum
        let totalDebts = debts.map(\.end).reportSum &+ borrowed.map(\.marginEnd).reportSum
        let startAssets = assets.map(\.start).reportSum
        let startDebts = debts.map(\.start).reportSum &+ borrowed.map(\.marginStart).reportSum
        let netStart = startAssets &- startDebts
        let netEnd = totalAssets &- totalDebts
        let closed = " · " + String(localized: "closed")
        let today = last.month == current
        let split = balanceSheetParts(assets, portfolio: portfolio, today: today, currency: ctx.currency)
        let owned = split.parts
        var owed = debts.map { line in
            ReportSheetPart(key: "a:\(line.account.id)", title: line.account.name + (line.account.archived ? closed : ""), section: line.section,
                            start: line.start, end: line.end)
        }
        for line in borrowed {
            let name = line.account.name
            // Where what the account held at the start isn't kept, neither is what it owed then. Ending
            // this month, the loan says what the cash is in.
            let start: Int64? = line.marginStart != 0 || !split.noStart.contains(name) ? line.marginStart : nil
            let cash = today ? portfolio?.accounts.first { $0.accountId == line.account.id }?.cash : nil
            owed.append(ReportSheetPart(key: "a:\(line.account.id):margin", title: String(localized: "Margin loan at \(name)"),
                                        section: SheetSection.linesOfCredit, start: start, end: line.marginEnd,
                                        line: cash.flatMap { cashByCurrency($0, currency: ctx.currency) }))
        }
        // Cash on hand is the Cash and bank section, so it counts cash at brokers.
        let liquidTotal = owned.filter { liquid.contains($0.section) }.map(\.end).reportSum
        let monthlySpending = Double(data.spending) / Double(Swift.max(1, data.months.count))
        // The list's own colour fills every bar (series-1 for what you own, series-2 for what you owe).
        func sections(_ order: [String], _ list: [ReportSheetPart], of total: Int64) -> [ReportBarRow] {
            let rows = order.map { s in (key: s, label: s, value: list.filter { $0.section == s }.map(\.end).reportSum) }.filter { $0.value != 0 }
            let showShares = total > 0 && !rows.contains { $0.value < 0 }
            return barRows(rows, colors: { _ in nil }, total: showShares ? total : nil, ctx, drill: false)
        }
        // A row whose start isn't known says only its share of what is owned, or of what is owed.
        func subtitle(_ start: Int64?, _ end: Int64, _ of: Int64?, owed: Bool = false) -> String? {
            guard let start else {
                guard let of else { return nil }
                let part = share(end, of)
                return owed ? String(localized: "\(part) of liabilities") : String(localized: "\(part) of assets")
            }
            let from = ctx.money(start)
            let change = ctx.money(end &- start)
            return String(localized: "From \(from) · Change \(change)") + (of.map { " · \(share(end, $0))" } ?? "")
        }
        // A line's own words over its figures: the cash at a broker by currency.
        func lineSubtitle(_ line: ReportSheetPart, _ of: Int64, owed: Bool) -> String? {
            let figures = [line.line, subtitle(line.start, line.end, of, owed: owed)].compactMap { $0 }
            return figures.isEmpty ? nil : figures.joined(separator: "\n")
        }
        // How the accounts with holdings changed, in one sentence under the assets.
        var investmentsNote: String?
        if let portfolio {
            var gains: [String: Int64] = [:]
            for account in portfolio.accounts { gains[account.accountId] = account.gain }
            let invested = counted.filter { gains[$0.account.id] != nil }
            if !invested.isEmpty {
                // The accounts' own change, which borrowing to buy doesn't add to.
                let moved = invested.map { ($0.debt ? $0.start &- $0.end : $0.end &- $0.start) &+ $0.marginStart &- $0.marginEnd }.reportSum
                let gained = invested.map { gains[$0.account.id] ?? 0 }.reportSum
                let change = ctx.signed(moved)
                let put = ctx.signed(moved &- gained)
                let gain = ctx.signed(gained)
                investmentsNote = String(localized: "Investments changed by \(change): \(put) put in, \(gain) from markets.")
            }
        }
        var statement: [ReportFigureRow] = []
        func part(_ title: String, _ order: [String], _ list: [ReportSheetPart], _ totalLabel: String, start totalStart: Int64, end total: Int64, note: String?,
                  held: [String: [ReportSheetPart]], owed: Bool = false) {
            statement.append(ReportFigureRow(key: "h:\(title)", title: title, style: .section))
            let scale = ReportSheetScale(order.map { group in list.filter { $0.section == group }.map(\.end).reportSum })
            for section in order where list.contains(where: { $0.section == section }) {
                let inSection = list.filter { $0.section == section }
                // A section with a line whose start isn't known has no start of its own.
                let known = inSection.compactMap { $0.start }
                let start: Int64? = known.count == inSection.count ? known.reportSum : nil
                let end = inSection.map(\.end).reportSum
                statement.append(ReportFigureRow(key: "s:\(title):\(section)", title: section, value: ctx.money(end), subtitle: subtitle(start, end, total, owed: owed), style: .group, bar: Double(end) / scale.span, barOrigin: scale.zero, barColor: owed ? 1 : 0))
                // Today's holdings stand in for the accounts' lines of their kinds, and fold when there are many.
                let holdings = held[section] ?? []
                for line in holdings {
                    statement.append(ReportFigureRow(key: line.key, title: line.title, value: ctx.money(line.end), subtitle: line.line, style: .child,
                                                     fold: "fold:\(section)", security: line.security))
                }
                for line in inSection where holdings.isEmpty || !line.kind {
                    statement.append(ReportFigureRow(key: line.key, title: line.title, value: ctx.money(line.end), subtitle: lineSubtitle(line, total, owed: owed),
                                                     style: .child))
                }
            }
            if list.isEmpty { statement.append(ReportFigureRow(key: "n:\(title)", title: String(localized: "None"), style: .muted)) }
            statement.append(ReportFigureRow(key: "t:\(title)", title: totalLabel, value: ctx.money(total), subtitle: subtitle(totalStart, total, nil), style: .total))
            if let note { statement.append(ReportFigureRow(key: "note:\(title)", title: note, style: .note)) }
        }
        let totalAssetsLabel = String(localized: "Total assets")
        let totalDebtsLabel = String(localized: "Total liabilities")
        let netWorth = String(localized: "Net worth")
        part(String(localized: "Assets"), assetSections, owned, totalAssetsLabel, start: startAssets, end: totalAssets, note: investmentsNote,
             held: split.holdings)
        part(String(localized: "Liabilities (owed)"), debtSections, owed, totalDebtsLabel, start: startDebts, end: totalDebts, note: nil, held: [:], owed: true)
        statement.append(ReportFigureRow(key: "__net", title: netWorth, value: ctx.money(netEnd), subtitle: subtitle(netStart, netEnd, nil),
                                         tone: netEnd < 0 ? .negative : .none, style: .net))
        if !apart.isEmpty {
            statement.append(ReportFigureRow(key: "h:apart", title: String(localized: "Not counted in net worth"), style: .section))
            for line in apart {
                // Under their own heading, not a group's: rows of their own, not a group's.
                statement.append(ReportFigureRow(key: "x:\(line.account.id)", title: "\(line.account.name) · \(line.section.lowercased())",
                                                 value: ctx.money(line.end), subtitle: subtitle(line.start, line.end, nil)))
            }
        }
        let mixed = lines.contains { $0.section == overdrawn || $0.section == inCredit }
        let periodChange = ctx.signed(netEnd &- netStart)
        let budgetCash = assets.filter { $0.account.onBudget && $0.account.kind == "cash" && $0.end > 0 }.map(\.end).reportSum
        let brokerCash = owned.filter { $0.key.hasSuffix(":cash") }.map(\.end).reportSum
        let otherCash = liquidTotal &- budgetCash &- brokerCash
        let endDate = Money.date(lastDay(last.month))
        let netText = ctx.money(netEnd)
        let startDate = Money.date(firstDay(first.month))
        let firstName = monthName(first.month)
        let lastName = monthName(last.month)
        var help = String(localized: "Balances at the start of \(firstName) and the end of \(lastName). Set an account's type, or leave it out of net worth, in its settings.")
        if mixed { help += " " + String(localized: "Accounts below zero count as owed and loans or cards above zero as owned, whatever their type.") }
        if !split.noStart.isEmpty {
            let names = nameList(split.noStart)
            help += " " + String(localized: "Start and change not shown by type, because what was held then isn't kept: \(names).")
        }
        if !split.whole.isEmpty {
            let names = nameList(split.whole)
            help += " " + String(localized: "Not broken down, because what was held then isn't kept: \(names).")
        }
        let comparable = portfolio?.accounts ?? []
        let conventionsChanged = comparable.contains { account in
            guard let start = account.startParts, let end = account.endParts else { return false }
            return start.funds != end.funds && start.byKind.contains { ["Stocks", "Funds"].contains($0.key) }
        }
        if conventionsChanged && split.noStart.isEmpty && split.whole.isEmpty {
            func equities(_ parts: PortfolioParts?) -> Int64 {
                (parts?.byKind ?? []).filter { ["Stocks", "Funds"].contains($0.key) }.map(\.value).reportSum
            }
            let change = comparable.map { equities($0.endParts) &- equities($0.startParts) }.reportSum
            let amount = ctx.money(abs(change))
            if change > 0 { help += " " + String(localized: "Stocks and funds together rose \(amount)") }
            if change < 0 { help += " " + String(localized: "Stocks and funds together fell \(amount)") }
        }
        // Net worth leads, with its change; what is owed says what share of what is owned it is
        // (the debt to assets ratio), as the Net worth report's Debts does.
        let debtShare = share(totalDebts, totalAssets)
        var result = ReportBalanceSheetModel(tiles: [
            ReportTile(label: netWorth, value: netText, note: String(localized: "\(periodChange) in this period"), tone: netEnd < 0 ? .negative : .none),
            ReportTile(label: totalAssetsLabel, value: ctx.money(totalAssets)),
            ReportTile(label: totalDebtsLabel, value: ctx.money(totalDebts), note: totalAssets > 0 ? String(localized: "\(debtShare) of assets") : nil),
        ], ownTotal: ctx.money(totalAssets), own: sections(assetSections, owned, of: totalAssets),
           oweTotal: ctx.money(totalDebts), owe: totalDebts > 0 ? sections(debtSections, owed, of: totalDebts) : [],
           statementAside: String(localized: "Net worth on \(endDate): \(netText)"),
           dates: String(localized: "Balances on \(startDate) and \(endDate)"), statement: statement, help: help)
        // The cash on hand (the Cash and bank section, so the cash at brokers too), and how many
        // months of the budget's spending in these months its own cash would last.
        var cashRows = [
            ReportFigureRow(key: "budget", title: String(localized: "Budget cash"), value: ctx.money(budgetCash)),
            ReportFigureRow(key: "broker", title: String(localized: "Broker cash"), value: ctx.money(brokerCash)),
        ]
        if otherCash != 0 { cashRows.append(ReportFigureRow(key: "other", title: String(localized: "Other cash"), value: ctx.money(otherCash))) }
        result.cash = ReportFigureCard(title: String(localized: "Cash"), figure: ctx.money(liquidTotal), tone: liquidTotal < 0 ? .negative : .none,
                                       rows: cashRows, footnote: coverageText(budgetCash, monthlySpending: monthlySpending))
        let accountScale = ReportSheetScale(assets.map(\.end))
        let grouped = Dictionary(grouping: owned, by: { $0.account ?? "" })
        var positions: [String: [String: [ReportFigureRow]]] = [:]
        if today, let portfolio {
            for holding in portfolio.holdings {
                let section = sectionOf(kind: holding.group)
                guard split.holdings[section] != nil else { continue }
                for position in holding.positions {
                    let id = position.account
                    let index = positions[id]?[section]?.count ?? 0
                    let title = holding.name.isEmpty ? holding.symbol : holding.name
                    let child = ReportFigureRow(key: "position:\(id):\(index):\(holding.key)", title: title, value: ctx.money(position.value),
                                                subtitle: shownSymbol(holding.symbol, title: title), style: .child, security: holding.key, positionAccount: id)
                    positions[id, default: [:]][section, default: []].append(child)
                }
            }
        }
        result.byAccount = Array(statement.prefix(1))
        for line in assets {
            let id = line.account.id
            let title = line.account.name + (line.account.archived ? closed : "")
            result.byAccount.append(ReportFigureRow(key: "group:" + id, title: title, value: ctx.money(line.end),
                subtitle: subtitle(line.start, line.end, totalAssets), style: .group, bar: Double(line.end) / accountScale.span, barOrigin: accountScale.zero))
            for piece in grouped[id] ?? [] {
                if piece.kind, let securities = positions[id]?[piece.section] {
                    result.byAccount += securities
                } else {
                    result.byAccount.append(ReportFigureRow(key: piece.key, title: piece.section, value: ctx.money(piece.end),
                        subtitle: piece.line ?? subtitle(piece.start, piece.end, totalAssets), style: .child))
                }
            }
        }
        result.byAccount += statement.drop(while: { $0.style != .total })
        let included = Set(counted.map { $0.account.id })
        if let portfolio, !portfolio.accounts.isEmpty, portfolio.accounts.allSatisfy({ included.contains($0.accountId) }) {
            let total = portfolio.total
            result.performance = ReportPerformanceScope(from: first.month, to: last.month, accounts: performanceAccounts(portfolio))
            // Worded as the Performance report words them, the end the total of the rest.
            let rows = [
                ReportFigureRow(key: "start", title: String(localized: "Start"), value: ctx.money(total.start)),
                ReportFigureRow(key: "put", title: String(localized: "Money put in"), value: ctx.signed(total.put)),
                ReportFigureRow(key: "gain", title: String(localized: "Gain"), value: ctx.signed(total.gain), tone: HoldingsPage.tone(total.gain)),
                ReportFigureRow(key: "end", title: String(localized: "End"), value: ctx.money(total.end), style: .total)
            ]
            // What needs saying about them goes in one footnote: the accounts first tracked in these
            // months, and how far their balances' own change is from the start, put in and gain.
            var notes: [String] = []
            let joined = portfolio.accounts.filter { $0.joined >= firstDay(first.month) && $0.joined <= lastDay(last.month) }
            if !joined.isEmpty {
                let names = nameList(joined.map { accountLabel(ctx, $0.accountId) })
                notes.append(String(localized: "First tracked in this period, so the value that day counts as money added: \(names)."))
            }
            let tracked = Set(portfolio.accounts.map(\.accountId))
            let moved = counted.filter { tracked.contains($0.account.id) }.map {
                ($0.debt ? $0.start &- $0.end : $0.end &- $0.start) &+ $0.marginStart &- $0.marginEnd
            }.reportSum
            let delta = moved &- total.put &- total.gain
            if delta != 0 {
                let balances = ctx.signed(moved)
                let difference = ctx.signed(delta)
                notes.append(String(localized: "The accounts' balances changed by \(balances), a difference of \(difference)."))
            }
            let change = total.end &- total.start
            result.investmentChange = ReportFigureCard(title: String(localized: "Investment change"), figure: ctx.signed(change), tone: HoldingsPage.tone(change),
                                                       rows: rows, footnote: notes.isEmpty ? nil : notes.joined(separator: " "))
            // The card says it in full, so the sentence under the assets goes.
            result.statement.removeAll { $0.style == .note }
            result.byAccount.removeAll { $0.style == .note }
            if today { result.securities = securityDetails(portfolio, ctx, assets: totalAssets) }
        }
        return result
    }

    /// Accounts that can be charted: chosen, with balances in the range, closed ones only if they held money.
    static func balanceAccounts(_ data: ReportData, _ ctx: ReportBudget, accounts: Set<String>) -> [ReportAccount] {
        guard let last = data.months.last else { return [] }
        return ctx.accounts.filter { a in
            chosen(accounts, a.id) && last.accounts.contains(a.id) && (!a.archived || data.months.contains { ($0.accounts[a.id] ?? 0) != 0 })
        }
    }

    /// The five largest balances, each with its own colour slot.
    static func defaultChartAccounts(_ data: ReportData, eligible: [ReportAccount]) -> [String: Int] {
        guard let last = data.months.last else { return [:] }
        let biggest = Set(eligible.reportSorted(descending: { (last.accounts[$0.id] ?? 0).magnitude }).prefix(5).map(\.id))
        var out: [String: Int] = [:]
        for (slot, account) in eligible.filter({ biggest.contains($0.id) }).enumerated() { out[account.id] = slot }
        return out
    }

    /// Adds an account to the chart in the first free colour slot (of eight), or takes it off.
    static func toggleChartAccount(_ chosen: [String: Int], eligible: [ReportAccount], id: String) -> [String: Int] {
        var next = chosen
        if chosen[id] != nil {
            next[id] = nil
            return next
        }
        let used = Set(eligible.compactMap { chosen[$0.id] })
        guard let slot = (0...7).first(where: { !used.contains($0) }) else { return chosen }
        next[id] = slot
        return next
    }

    static func balancesView(_ data: ReportData, _ ctx: ReportBudget, accounts: Set<String>, picked: [String: Int]?) -> ReportBalancesModel {
        let keys = data.months.map(\.month)
        let last = data.months[data.months.count - 1]
        let eligible = balanceAccounts(data, ctx, accounts: accounts)
        let chosen = picked ?? defaultChartAccounts(data, eligible: eligible)
        let shown = eligible.filter { chosen[$0.id] != nil }
        func values(_ id: String) -> [Int64] { data.months.map { $0.accounts[id] ?? 0 } }
        struct Stat { var account: ReportAccount; var start: Int64; var end: Int64; var low: Int64; var high: Int64 }
        let stats = eligible.map { a -> Stat in
            let v = values(a.id)
            return Stat(account: a, start: data.openingAccounts?[a.id] ?? v.first ?? 0, end: v.last ?? 0, low: v.min() ?? 0, high: v.max() ?? 0)
        }
        let mover = stats.reportSorted(descending: { ($0.end &- $0.start).magnitude }).first
        let chart = shown.isEmpty ? nil : linesModel(
            label: String(localized: "Balance of each chosen account at the end of each month"), keys: keys,
            series: shown.map { a in ReportLineSeries(key: a.id, label: a.name, color: chosen[a.id] ?? 0, values: values(a.id).map { Double($0) }) },
            format: { ctx.money(rounding: $0) }, axis: moneyAxis, unit: ctx.axisUnit)
        let firstName = monthName(keys[0])
        var moverNote: String?
        if let mover {
            let moved = ctx.signed(mover.end &- mover.start)
            moverNote = String(localized: "\(moved) since \(firstName) began")
        }
        let closed = " · " + String(localized: "closed")
        let rows = stats.map { s -> ReportFigureRow in
            let start = ctx.money(s.start)
            let change = ctx.money(s.end &- s.start)
            let low = ctx.money(s.low)
            let high = ctx.money(s.high)
            return ReportFigureRow(key: s.account.id, title: s.account.name + (s.account.archived ? closed : ""), value: ctx.money(s.end),
                                   subtitle: String(localized: "Start \(start) · Change \(change) · Lowest \(low) · Highest \(high)"),
                                   tone: s.end &- s.start < 0 ? .negative : .none)
        }
        return ReportBalancesModel(tiles: [
            ReportTile(label: String(localized: "On the chart"), value: String(localized: "\(shown.count) of \(eligible.count)", locale: .app),
                       note: String(localized: "up to 8 at a time")),
            ReportTile(label: String(localized: "Their balance now"), value: ctx.money(shown.map { last.accounts[$0.id] ?? 0 }.reportSum)),
            ReportTile(label: String(localized: "Biggest change"), value: mover?.account.name ?? "—", note: moverNote),
        ], chips: eligible.map { a in ReportAccountChip(id: a.id, name: a.name, slot: chosen[a.id], enabled: chosen[a.id] != nil || shown.count < 8) },
           chosen: chosen, chart: chart, legend: shown.map { ReportLegendItem(label: $0.name, color: chosen[$0.id] ?? 0, line: true) },
           rows: rows)
    }

    static func ageView(_ data: ReportData) -> ReportAgeModel {
        let keys = data.months.map(\.month)
        let values: [Int64?] = keys.map { data.ageOfMoneyByMonth[$0] ?? nil }
        let known = values.compactMap { $0 }
        let changed = known.count > 1
        let delta = changed ? (known[known.count - 1] &- known[0]) : 0
        // "+3 days" or "-3 days", the sign kept with the number.
        let lost = -delta
        let deltaText = delta >= 0 ? String(localized: "+\(delta) days", locale: .app) : String(localized: "-\(lost) days", locale: .app)
        let cashAge = String(localized: "Cash age")
        return ReportAgeModel(tiles: [
            ReportTile(label: cashAge, value: daysText(data.ageOfMoney)),
            ReportTile(label: String(localized: "Change"), value: changed ? deltaText : "—", note: changed ? String(localized: "over these months") : nil,
                       tone: changed ? (delta >= 0 ? .positive : .negative) : .none),
            ReportTile(label: String(localized: "Highest"), value: known.max().map { daysText($0) } ?? "—"),
            ReportTile(label: String(localized: "Lowest"), value: known.min().map { daysText($0) } ?? "—"),
        ], chart: linesModel(label: String(localized: "Cash age at the end of each month, in days"), keys: keys,
                             series: [ReportLineSeries(key: "line", label: cashAge, color: 0, values: values.map { $0.map { Double($0) } })],
                             format: { value in
                                 let number = jsNumber(value)
                                 return String(localized: "\(number) days", comment: "Days on a chart's readout; the number may have decimals")
                             },
                             axis: { value in
                                 let number = jsNumber(value)
                                 return String(localized: "\(number)d", comment: "Days on a chart's axis, as 30d")
                             }, unit: nil),
           rows: keys.enumerated().map { i, m in
               var delta: String?
               if i > 0, let prior = values[i - 1], let value = values[i] {
                   let change = AppLanguage.leftToRight((value > prior ? "+" : "") + String(value - prior))
                   delta = String(localized: "reports.age.change", defaultValue: "Change \(change)", comment: "How many days the cash age moved since the month before, as Change +3.")
               }
               return ReportFigureRow(key: m, title: monthName(m, short: true), value: values[i].map { "\($0)" } ?? "—", subtitle: delta)
           })
    }

    // MARK: Investments

    /// A rate of return as "+3.4%", or a dash where there is none.
    private static func rateText(_ rate: Double?) -> String {
        rate.map { HoldingsPage.figure(HoldingsPage.percent($0, signed: true)) } ?? "—"
    }

    /// A share of the holdings as "63%".
    private static func shareText(_ share: Double) -> String {
        HoldingsPage.figure(HoldingsPage.percent(Swift.max(0, share)))
    }

    /// How many months of the budget's spending its cash would last, said under the cash: one decimal
    /// under ten months, whole months up to ten years, and no more than that past them. Nothing
    /// without cash or spending to compare.
    static func coverageText(_ budgetCash: Int64, monthlySpending: Double) -> String? {
        guard budgetCash > 0, monthlySpending > 0 else { return nil }
        let months = Double(budgetCash) / monthlySpending
        guard months.isFinite else { return nil }
        if months > 120 { return String(localized: "Budget cash covers more than 10 years of budget spending.") }
        if months < 10 {
            let tenths = fixed(months, 1)
            if !tenths.hasSuffix(".0") {
                let count = AppLanguage.leftToRight(tenths)
                return String(localized: "Budget cash covers \(count) months of budget spending.")
            }
        }
        // Let the catalog choose the plural form for whole months, including rounded counts.
        let whole = jround(months)
        guard whole > 0 else { return nil }
        return String(localized: "Budget cash covers \(whole) months of budget spending.", locale: .app)
    }

    private static func rateTone(_ rate: Double?) -> ReportTone {
        guard let rate else { return .none }
        return rate > 0 ? .positive : rate < 0 ? .negative : .none
    }

    /// Whether a kind is one of the engine's two for a holding no source gave a kind: such holdings are called Other investments.
    private static func unknownKind(_ key: String) -> Bool {
        key == "Holdings" || key == "Other holdings"
    }

    /// An account's name, or its id when the budget no longer has it.
    private static func accountLabel(_ ctx: ReportBudget, _ id: String) -> String {
        let name = ctx.accountName(id)
        return name.isEmpty ? id : name
    }

    /// The key a holding or a part of one is grouped under on Allocation's ring split `by` "kind",
    /// "type" or "currency": the same for the ring's slices and for the holdings a pick lists.
    /// Holdings no source gave a kind are one part, as on the balance sheet.
    static func allocationKey(_ by: String, kind: String, instrument: String, currency: String) -> String {
        switch by {
        case "currency": return currency
        case "type": return instrument.isEmpty ? kind : instrument
        default: return unknownKind(kind) ? "Holdings" : kind
        }
    }

    /// The accounts a link to Performance asks for: those the investments report counted, and
    /// those it couldn't (so the page says why), never none.
    private static func performanceAccounts(_ portfolio: Portfolio) -> [String] {
        Array(Set(portfolio.accounts.map(\.accountId) + portfolio.unfilled)).sorted()
    }

    static func securityRows(_ title: String, value: Int64, cost: Int64?, gain: Int64?, rate: Double?,
                             currency: String, basis: Int64, label: String) -> [ReportFigureRow] {
        var rows = [ReportFigureRow(key: "value", title: title, value: Money.format(value, currency: currency))]
        // Its share, with what it is a share of under it: "Total assets $153,670.00".
        if basis > 0 && value > 0 {
            let whole = Money.format(basis, currency: currency)
            rows.append(ReportFigureRow(key: "weight", title: String(localized: "reports.share", defaultValue: "Share", comment: "A holding's part of everything held, before its percentage."),
                                        value: share(value, basis), subtitle: "\(label) \(whole)"))
        }
        guard let cost else {
            rows.append(ReportFigureRow(key: "coverage", title: String(localized: "What it cost isn't known for every account holding it, so its gain and return aren't shown."), style: .muted))
            return rows
        }
        rows.append(ReportFigureRow(key: "cost", title: String(localized: "Cost"), value: Money.format(cost, currency: currency)))
        if let gain { rows.append(ReportFigureRow(key: "gain", title: String(localized: "Unrealised gain"), value: ReportBudget.signed(gain, currency: currency), tone: HoldingsPage.tone(gain))) }
        if let rate { rows.append(ReportFigureRow(key: "rate", title: String(localized: "Return on cost"), value: rateText(rate), tone: rateTone(rate))) }
        return rows
    }

    private static func securityDetails(_ p: Portfolio, _ ctx: ReportBudget, assets: Int64? = nil) -> [String: SecurityDetail] {
        var result: [String: SecurityDetail] = [:]
        let basis = assets ?? p.allocation.positiveTotal ?? p.allocation.total
        // What each holding paid, found by its key: not searched for again for every holding.
        let paid = Dictionary(p.income.byHolding.map { ($0.key, $0.payments) }, uniquingKeysWith: { first, _ in first })
        for h in p.holdings {
            let title = h.name.isEmpty ? h.symbol : h.name
            let what = [shownSymbol(h.symbol, title: title), instrumentText(h)].compactMap { $0 }.joined(separator: " · ")
            let label = assets == nil ? String(localized: "Positive balances") : String(localized: "Total assets")
            var rows = securityRows(what.isEmpty ? String(localized: "Value") : what, value: h.value, cost: h.cost, gain: h.gain, rate: h.rate,
                                    currency: ctx.currency, basis: basis, label: label)
            if h.positions.isEmpty && h.accounts.count > 1 {
                // A previous engine supplied only the combined amount. Keep its scope visible.
                rows[0].subtitle = nameList(h.accounts.map { accountLabel(ctx, $0) })
            }
            let positions = h.positions.map { r -> ReportFigureRow in
                var note = [Money.date(r.date)]
                if let own = HoldingsPage.ownAmount(r.amount, code: r.currency, budget: ctx.currency) { note.append(own) }
                if let cost = r.cost {
                    let text = ctx.money(cost)
                    note.append(String(localized: "Cost \(text)"))
                }
                if let gain = r.gain {
                    let text = ctx.signed(gain)
                    note.append(String(localized: "Gain \(text)"))
                }
                return ReportFigureRow(key: r.account, title: accountLabel(ctx,r.account), value: ctx.money(r.value), subtitle: note.joined(separator: " · "))
            }
            let payments = (paid[h.key] ?? []).enumerated().map { index, r -> ReportFigureRow in
                let tax = ctx.signed(r.tax)
                return ReportFigureRow(key: "\(r.account):\(r.month):\(index)", title: accountLabel(ctx,r.account) + " · " + monthName(r.month, short: true),
                                       value: ctx.money(r.dividends), subtitle: r.tax == 0 ? nil : String(localized: "Tax withheld \(tax)"),
                                       positionAccount: r.account)
            }
            result[h.key] = SecurityDetail(title: title, kind: h.group, instrument: h.instrument,
                                             currency: h.currency, rows: rows, positions: positions, payments: payments,
                                             values: Dictionary(h.positions.map { ($0.account, $0.value) }, uniquingKeysWith: { $0 &+ $1 }),
                                             amounts: h.positions, budgetCurrency: ctx.currency, basis: basis, basisLabel: label, accountIDs: Set(h.accounts))
        }
        return result
    }

    static func performanceView(_ portfolio: Portfolio, _ ctx: ReportBudget, today: String) -> ReportPerformanceModel {
        let keys = portfolio.months.map(\.month)
        let total = portfolio.total
        let format: (Double) -> String = { ctx.money(rounding: $0) }
        let gainLabel = String(localized: "Gain")
        let putLabel = String(localized: "Money put in")
        let returnLabel = String(localized: "Return")
        var yearly: String?
        if let rate = total.yearly {
            let text = rateText(rate)
            yearly = String(localized: "\(text) a year")
        }
        // What trades realised of the gain, where the accounts' trades are on record.
        var realised: String?
        if let amount = total.realised {
            let text = ctx.signed(amount)
            realised = String(localized: "Realised \(text)")
        }
        let tiles = [
            ReportTile(label: String(localized: "Value now"), value: ctx.money(total.end)),
            ReportTile(label: gainLabel, value: ctx.signed(total.gain), note: realised, tone: HoldingsPage.tone(total.gain)),
            ReportTile(label: returnLabel, value: rateText(total.rate), note: yearly, tone: rateTone(total.rate)),
            ReportTile(label: putLabel, value: ctx.signed(total.put)),
        ]
        // The six largest accounts have a colour each; the rest share one.
        let ranked = portfolio.accounts.reportSorted(descending: { $0.end })
        let named = Array(ranked.prefix(6))
        let rest = ranked.dropFirst(6).map(\.accountId)
        var series = named.enumerated().map { index, account in
            ReportColumnSeries(key: account.accountId, label: accountLabel(ctx, account.accountId), color: index,
                               values: portfolio.months.map { Double($0.byAccount[account.accountId] ?? 0) })
        }
        if !rest.isEmpty {
            series.append(ReportColumnSeries(key: "__other", label: String(localized: "Other"), color: ReportColors.other,
                                             values: portfolio.months.map { month in Double(rest.map { month.byAccount[$0] ?? 0 }.reportSum) }))
        }
        // The money put in: the value at the start and everything added since. What stands above it is the gain.
        var running = total.start
        let putIn = portfolio.months.map { month -> Double? in
            running = running &+ month.put
            return Double(running)
        }
        let value = columnModel(label: String(localized: "Value"), keys: keys, series: series, format: format, axis: moneyAxis, unit: ctx.axisUnit,
                                line: ReportLineOverlay(label: putLabel, color: ReportColors.line, values: putIn))
        let valueLegend = series.map { ReportLegendItem(label: $0.label, color: $0.color) } + [ReportLegendItem(label: putLabel, color: ReportColors.line, line: true)]
        let gains = portfolio.months.map { Double($0.gain) }
        var monthly = columnModel(label: String(localized: "Gain each month"), keys: keys, series: [
            ReportColumnSeries(key: "gain", label: gainLabel, color: ReportColors.positive, values: gains.map { Swift.max(0, $0) }),
            ReportColumnSeries(key: "loss", label: String(localized: "Loss"), color: ReportColors.negative, values: gains.map { Swift.min(0, $0) }),
        ], format: { ctx.signed(jround($0)) }, axis: moneyAxis, unit: ctx.axisUnit)
        // A month is a gain or a loss, never both: their total would only say it twice.
        monthly.readouts = monthly.readouts.map { row in row.filter { $0.color != nil } }
        let sparse = portfolio.accounts.filter(\.sparse).map { accountLabel(ctx, $0.accountId) }
        var gainNote: String?
        if !sparse.isEmpty {
            let names = nameList(sparse)
            gainNote = String(localized: "Valued only when updated, so a gain shows in the month of the next update: \(names).")
        }
        var details: [String: [ReportFigureRow]] = [:]
        var rows: [ReportFigureRow] = []
        var notes: [String] = []
        for account in portfolio.accounts {
            let id = account.accountId
            let name = accountLabel(ctx, id)
            let gained = ctx.signed(account.gain)
            let rate = rateText(account.rate)
            let source = Investments.sourceName(["source": .string(account.source)])
            rows.append(ReportFigureRow(key: id, title: name, value: ctx.money(account.end), subtitle: "\(gainLabel) \(gained) · \(returnLabel) \(rate)"))
            details[id] = [
                ReportFigureRow(key: "\(id):source", title: String(localized: "Kept up to date by"), value: source, style: .child),
                ReportFigureRow(key: "\(id):start", title: String(localized: "Start"), value: ctx.money(account.start), style: .child),
                ReportFigureRow(key: "\(id):put", title: String(localized: "Money put in"), value: ctx.signed(account.put), style: .child),
                ReportFigureRow(key: "\(id):gain", title: gainLabel, value: gained, tone: HoldingsPage.tone(account.gain), style: .child),
                ReportFigureRow(key: "\(id):end", title: String(localized: "End"), value: ctx.money(account.end), style: .child),
            ]
            // What to know about this account's figures: old prices, days counted on an estimate, sections its statement lacks.
            var said: [String] = []
            if !account.asOf.isEmpty && account.asOf < Dates.addDays(today, -4) {
                let date = Money.date(account.asOf)
                said.append(String(localized: "Prices from \(date)") + " · " + String(localized: "These prices are a few days old."))
            }
            if account.estimatedDays > 0 {
                let count = account.estimatedDays
                said.append(String(localized: "On \(count) days the value jumped with no deposit or transfer listed, so those changes are counted as money moved, not as gains. Add the Transfers section to your Flex Query for exact figures.", locale: .app))
            }
            let lacking = account.missing.compactMap { HoldingsPage.lack($0) }
            if !lacking.isEmpty {
                said.append(String(localized: "Your Flex Query leaves some sections out, so parts of this page are missing:") + " " + lacking.joined(separator: " "))
            }
            if !said.isEmpty { notes.append(name + ": " + said.joined(separator: " ")) }
        }
        if !portfolio.unfilled.isEmpty {
            let names = nameList(portfolio.unfilled.map { accountLabel(ctx, $0) })
            notes.append(String(localized: "Not counted here, because nothing keeps them up to date: \(names).") + " "
                         + String(localized: "Connect Interactive Brokers, or bring in the positions file your broker lets you download."))
        }
        let startDate = keys.first.map { Money.date(firstDay($0)) } ?? ""
        let endDate = keys.last.map { Money.date(lastDay($0)) } ?? ""
        var result = ReportPerformanceModel(tiles: tiles, value: value, valueLegend: valueLegend, gain: monthly, gainNote: gainNote,
                                      dates: String(localized: "Balances on \(startDate) and \(endDate)"), accounts: rows, details: details, notes: notes)
        // Each month's split as amounts alone: only the month pinned is worded (`monthRows`).
        result.currency = ctx.currency
        let titles = Dictionary(portfolio.accounts.map { ($0.accountId, accountLabel(ctx, $0.accountId)) }, uniquingKeysWith: { first, _ in first })
        for m in portfolio.months where !m.split.isEmpty {
            result.splits[m.month] = portfolio.accounts.compactMap { a -> ReportAccountSplit? in
                let id = a.accountId
                guard let s = m.split[id], let end = m.byAccount[id] else { return nil }
                return ReportAccountSplit(account: id, title: titles[id] ?? id, start: s.start, put: s.put, gain: s.gain, end: end)
            }
        }
        var cumulative: Int64 = 0
        let values = portfolio.months.map { m -> Double? in cumulative &+= m.gain; return Double(cumulative) }
        result.cumulative = linesModel(label: gainLabel, keys: keys, series: [ReportLineSeries(key: "gain", label: gainLabel, color: 0, values: values)],
                                        format: { ctx.signed(jround($0)) }, axis: moneyAxis, unit: ctx.axisUnit)
        guard portfolio.months.contains(where: { $0.rate != nil }) else { return result }
        let pct: (Double) -> String = { rateText($0 / 100) }
        result.returns = linesModel(label: returnLabel, keys: keys, series: [ReportLineSeries(key: "return", label: returnLabel, color: 1,
            values: portfolio.months.map { $0.rate.map { $0 * 100 } })], format: pct, axis: pct, unit: nil)
        return result
    }

    /// What the accounts hold today, together: by kind, by account and by currency, then the
    /// holdings themselves, merged across accounts.
    static func allocationView(_ portfolio: Portfolio, _ ctx: ReportBudget, today: String) -> ReportAllocationModel {
        let held = portfolio.allocation
        // One way of splitting the holdings, largest first: the first seven parts have a colour each,
        // and a part can say more under its name.
        let positive = held.positiveTotal ?? held.total
        func ring(_ fallback: [PortfolioPart], group: (AllocationComponent) -> String, name: (String) -> String, note: (PortfolioPart) -> String?) -> ReportAllocationRing {
            let pieces = Dictionary(grouping: held.components, by: group)
            let parts = pieces.isEmpty ? fallback : pieces.map { key, items -> PortfolioPart in
                let net = items.map(\.value).reportSum
                let gross = items.map { max(0, $0.value) }.reportSum
                let share = positive > 0 ? Double(gross) / Double(positive) : 0
                return PortfolioPart(key: key, value: net, share: share, amount: fallback.first { $0.key == key && $0.value == net }?.amount)
            }
            let ranked = parts.filter { $0.value != 0 || $0.share > 0 }.sorted {
                if $0.share == $1.share { return $0.key < $1.key }
                return $0.share > $1.share
            }
            let most = ranked.first?.share ?? 0
            var slices: [ReportSlice] = []
            var rows: [ReportBarRow] = []
            var others: Int64 = 0
            for (index, part) in ranked.enumerated() {
                let color = index <= 6 ? index : ReportColors.other
                let label = name(part.key)
                let gross = pieces[part.key]?.map { max(0, $0.value) }.reportSum ?? part.value
                rows.append(ReportBarRow(key: part.key, label: label, valueText: ctx.money(part.value), detail: gross > 0 && positive > 0 ? shareText(part.share) : nil,
                                         color: color, fraction: most > 0 ? max(0, part.share) / most : 0, note: note(part)))
                if positive <= 0 || gross <= 0 { continue }
                if color == ReportColors.other {
                    others = others &+ gross
                } else {
                    slices.append(ReportSlice(key: part.key, label: label, value: gross, valueText: ctx.money(gross), color: color))
                }
            }
            if others > 0 {
                slices.append(ReportSlice(key: "__other", label: String(localized: "Other"), value: others, valueText: ctx.money(others), color: ReportColors.other))
            }
            return ReportAllocationRing(amounts: Dictionary(ranked.map { ($0.key, $0.value) }, uniquingKeysWith: &+), slices: slices, rows: rows)
        }
        let cashWeight = held.components.isEmpty ? max(0, held.cash) : held.components.filter { $0.kind == "Cash" }.map { max(0, $0.value) }.reportSum
        let cashShare = positive > 0 ? Double(cashWeight) / Double(positive) : 0
        var tiles = [
            ReportTile(label: String(localized: "Holdings"), value: "\(held.count)", note: ctx.money(held.net ?? held.total)),
            ReportTile(label: String(localized: "Largest holding"), value: positive > 0 ? held.largestShare.map { shareText($0) } ?? "—" : "—", note: portfolio.holdings.first { $0.value > 0 && positive > 0 }?.name),
            ReportTile(label: String(localized: "Top five holdings"), value: positive > 0 ? held.topFiveShare.map { shareText($0) } ?? "—" : "—"),
            ReportTile(label: String(localized: "Cash"), value: positive > 0 ? shareText(cashShare) : "—", note: ctx.money(held.cash)),
        ]
        let unrealisedLabel = String(localized: "Unrealised gain")
        let costLabel = String(localized: "Return on cost")
        if let unrealised = held.unrealised {
            let note = held.unrealisedRate.map { "\(costLabel) \(rateText($0))" }
            tiles.append(ReportTile(label: unrealisedLabel, value: ctx.signed(unrealised), note: note, tone: HoldingsPage.tone(unrealised)))
        }
        let several = portfolio.accounts.count > 1
        let shareLabel = String(localized: "reports.share", defaultValue: "Share", comment: "A holding's part of everything held, before its percentage.")
        var rows: [ReportFigureRow] = []
        for (index, holding) in portfolio.holdings.enumerated() {
            var parts: [String] = []
            // What it is, its symbol where it isn't the row's title, and its worth in its own currency.
            let title = holding.name.isEmpty ? holding.symbol : holding.name
            if let what = instrumentText(holding) { parts.append(what) }
            if let symbol = shownSymbol(holding.symbol, title: title) { parts.append(symbol) }
            if let own = HoldingsPage.ownAmount(holding.amount, code: holding.currency, budget: ctx.currency) { parts.append(own) }
            if several { parts.append(nameList(holding.accounts.map { accountLabel(ctx, $0) })) }
            if holding.value > 0 { parts.append("\(shareLabel) \(shareText(holding.share))") }
            if let gain = holding.gain { parts.append("\(unrealisedLabel) \(ctx.signed(gain))") }
            if let rate = holding.rate { parts.append("\(costLabel) \(rateText(rate))") }
            rows.append(ReportFigureRow(key: "\(index):\(holding.key)", title: holding.name.isEmpty ? holding.symbol : holding.name, value: ctx.money(holding.value),
                                        subtitle: parts.isEmpty ? nil : parts.joined(separator: " · ")))
        }
        // Each account's prices' date where there are several accounts, or where they're a few days old.
        var notes: [String] = []
        for account in portfolio.accounts where !account.asOf.isEmpty {
            let stale = account.asOf < Dates.addDays(today, -4)
            if !several && !stale { continue }
            let date = Money.date(account.asOf)
            let prices = String(localized: "Prices from \(date)")
            notes.append(accountLabel(ctx, account.accountId) + ": " + prices + (stale ? " · " + String(localized: "These prices are a few days old.") : ""))
        }
        var asOf: String?
        if !held.asOf.isEmpty {
            let date = Money.date(held.asOf)
            asOf = String(localized: "Prices from \(date)")
        }
        // Holdings no source gave a kind for are one part, Other investments, as on the balance sheet.
        var kinds: [PortfolioPart] = []
        for part in held.byKind {
            if unknownKind(part.key), let at = kinds.firstIndex(where: { unknownKind($0.key) }) {
                kinds[at].value = kinds[at].value &+ part.value
                kinds[at].share += part.share
            } else {
                // Under the key its holdings are picked by (`allocationKey`).
                var part = part
                part.key = allocationKey("kind", kind: part.key, instrument: "", currency: "")
                kinds.append(part)
            }
        }
        if let net = held.net, net != positive {
            let text = ctx.money(positive)
            notes.insert(String(localized: "Positive balances \(text)"), at: 0)
            for component in held.components where component.value < 0 {
                notes.append([accountLabel(ctx, component.account), HoldingsPage.instrumentName(component.instrument),
                              component.currency, ctx.signed(component.value)].joined(separator: " · "))
            }
        }
        var reconciliation: [String] = []
        if let balance = held.balance, let net = held.net, balance != net || held.reconcile.contains(where: { $0.ledger != $0.statement }) {
            let amount = ctx.money(balance)
            let difference = ctx.signed(balance &- net)
            let day = held.balanceOn.isEmpty ? "" : " · " + Money.date(held.balanceOn)
            reconciliation.append(String(localized: "Account balance \(amount)") + day + " · " + String(localized: "Difference \(difference)"))
            for row in held.reconcile where row.statement != row.ledger {
                var line = [accountLabel(ctx, row.account), Money.date(row.asOf), fromTo(ctx.money(row.statement), ctx.money(row.ledger))]
                if row.moved != 0 { line.append(String(localized: "Transfer") + " " + ctx.signed(row.moved)) }
                let rest = row.ledger &- row.statement &- row.moved
                if rest != 0 { line.append(String(localized: "Difference") + " " + ctx.signed(rest)) }
                reconciliation.append(line.joined(separator: " · "))
            }
        }
        func ofParent(_ part: PortfolioPart) -> String? {
            guard let parent = held.byInstrument.first(where: { $0.key == part.key })?.parent,
                  parent != part.key, part.share > 0,
                  let whole = held.byKind.first(where: { $0.key == parent })?.share, whole > 0 else { return nil }
            let name = HoldingsPage.kindName(parent)
            let weight = shareText(part.share / whole)
            return String(localized: "reports.shareOfGroup", defaultValue: "\(weight) of \(name)", comment: "An investment type's share of its parent group, for example 80% of Funds.")
        }
        // Each ring groups the holdings by the key a pick filters them by, so a slice lists its own.
        return ReportAllocationModel(securities: securityDetails(portfolio, ctx),
                                     byType: held.byInstrument.isEmpty && held.components.isEmpty ? nil : ring(held.byInstrument, group: { allocationKey("type", kind: $0.kind, instrument: $0.instrument, currency: $0.currency) },
                                                  name: HoldingsPage.instrumentName, note: ofParent),
                                     reconciliation: reconciliation, currency: ctx.currency, tiles: tiles, total: ctx.money(held.net ?? held.total), asOf: asOf,
                                     byKind: ring(kinds, group: { allocationKey("kind", kind: $0.kind, instrument: $0.instrument, currency: $0.currency) },
                                                  name: { unknownKind($0) ? SheetSection.otherInvestments : HoldingsPage.kindName($0) },
                                                  note: { _ in nil }),
                                     byAccount: ring(held.byAccount, group: { $0.account }, name: { accountLabel(ctx, $0) }, note: { _ in nil }),
                                     // A currency's own amount, where it isn't the budget's.
                                     byCurrency: ring(held.byCurrency, group: { allocationKey("currency", kind: $0.kind, instrument: $0.instrument, currency: $0.currency) },
                                                      name: { AppLanguage.leftToRight($0) },
                                                      note: { HoldingsPage.ownAmount($0.amount, code: $0.key, budget: ctx.currency) }),
                                     holdings: rows, notes: notes)
    }

    /// What the accounts earned and were charged over the range: by month, then line by line.
    static func investmentIncomeView(_ portfolio: Portfolio, _ ctx: ReportBudget) -> ReportInvestmentIncomeModel {
        let paid = portfolio.income
        // Commissions on trades are known by the month for accounts with their trades on record, and
        // as one figure a statement for the rest: together they are what trades cost.
        let tradedByMonth = paid.months.contains(where: { $0.commissions != nil })
        let monthlyCommissions = paid.months.map { $0.commissions ?? 0 }.reportSum
        let scoped = paid.byAccount.contains { $0.untied != nil }
        let commissions = scoped ? monthlyCommissions : monthlyCommissions &+ paid.commissions.map(\.amount).reportSum
        let commissionsLabel = String(localized: "Commissions on trades")
        let earned = paid.dividends &+ paid.interest
        let costs = paid.tax &+ paid.fees &+ commissions
        let net = earned &+ costs &+ paid.other
        let dividends = String(localized: "Dividends")
        let interest = String(localized: "Interest")
        let tax = String(localized: "Tax withheld")
        let fees = String(localized: "Fees")
        let other = String(localized: "Other")
        let netLabel = String(localized: "Net")
        let yieldText = paid.yieldRate.map { HoldingsPage.figure(HoldingsPage.tenths($0)) } ?? "—"
        let earnedLabel = String(localized: "Dividends and interest")
        let costsLabel = String(localized: "Fees, tax and commissions")
        let tiles = [
            ReportTile(label: earnedLabel, value: ctx.signed(earned), tone: HoldingsPage.tone(earned)),
            ReportTile(label: costsLabel, value: ctx.signed(costs), tone: costs < 0 ? .negative : .none),
            ReportTile(label: netLabel, value: ctx.signed(net), tone: HoldingsPage.tone(net)),
            ReportTile(label: String(localized: "Yield"), value: yieldText, note: String(localized: "Income over the average value")),
        ]
        // Dividends and interest stand above the line; tax, fees and the commissions known by the month hang below it.
        let keys = paid.months.map(\.month)
        struct Line { var key: String; var label: String; var color: Int; var values: [Int64] }
        let lines = [
            Line(key: "dividends", label: dividends, color: 0, values: paid.months.map(\.dividends)),
            Line(key: "interest", label: interest, color: 2, values: paid.months.map(\.interest)),
            Line(key: "tax", label: tax, color: 7, values: paid.months.map(\.tax)),
            Line(key: "fees", label: fees, color: 3, values: paid.months.map(\.fees)),
            Line(key: "commissions", label: commissionsLabel, color: 1, values: paid.months.map { $0.commissions ?? 0 }),
            Line(key: "other", label: other, color: ReportColors.other, values: paid.months.map(\.other)),
        ].filter { line in line.values.contains { $0 != 0 } }
        let series = lines.map { line in ReportColumnSeries(key: line.key, label: line.label, color: line.color, values: line.values.map { Double($0) }) }
        let chart = series.isEmpty ? nil : columnModel(label: String(localized: "Income and costs"), keys: keys, series: series,
                                                       format: { ctx.signed(jround($0)) }, axis: moneyAxis, unit: ctx.axisUnit)
        let months = paid.months.map { m -> ReportFigureRow in
            let traded = m.commissions ?? 0
            let total = m.dividends &+ m.interest &+ m.tax &+ m.fees &+ traded &+ m.other
            let figures: [(label: String, amount: Int64)] = [(dividends, m.dividends), (interest, m.interest), (tax, m.tax), (fees, m.fees),
                                                             (commissionsLabel, traded), (other, m.other)]
            let parts = figures.filter { $0.amount != 0 }.map { "\($0.label) \(ctx.signed($0.amount))" }
            return ReportFigureRow(key: m.month, title: monthName(m.month, short: true), value: ctx.signed(total),
                                   subtitle: parts.isEmpty ? nil : parts.joined(separator: " · "), tone: total < 0 ? .negative : .none)
        }
        var rows: [ReportFigureRow] = []
        let totals: [(key: String, label: String, amount: Int64)] = [
            ("dividends", dividends, paid.dividends), ("interest", interest, paid.interest), ("tax", tax, paid.tax), ("fees", fees, paid.fees),
            ("other", other, paid.other),
        ]
        for line in totals where line.amount != 0 {
            rows.append(ReportFigureRow(key: line.key, title: line.label, value: ctx.signed(line.amount), tone: line.amount < 0 ? .negative : .none))
        }
        // The commissions known by the month, in the range.
        if tradedByMonth && monthlyCommissions != 0 {
            rows.append(ReportFigureRow(key: "commissions", title: commissionsLabel, value: ctx.signed(monthlyCommissions),
                                        tone: monthlyCommissions < 0 ? .negative : .none))
        }
        // For an account whose trades aren't known by the month, its statement gives their commissions as one figure, over its own dates.
        for (index, charge) in paid.commissions.enumerated() where charge.amount != 0 {
            let start = Money.date(charge.from)
            let end = Money.date(charge.to)
            let span = String(localized: "\(start) to \(end)")
            rows.append(ReportFigureRow(key: "commissions:\(index)", title: commissionsLabel, value: ctx.signed(charge.amount),
                                        subtitle: accountLabel(ctx, charge.accountId) + " · " + span, tone: charge.amount < 0 ? .negative : .none))
        }
        rows.append(ReportFigureRow(key: "__net", title: netLabel, value: ctx.signed(net), tone: net < 0 ? .negative : .none, style: .total))
        // With several accounts reporting, each one's part of the totals: what it earned, and the tax,
        // fees and trade commissions it was charged, so the rows add up to the tiles.
        var accounts: [ReportFigureRow] = []
        if paid.byAccount.count > 1 {
            for account in paid.byAccount {
                let id = account.accountId
                let accountEarned = account.dividends &+ account.interest
                let accountCosts = account.tax &+ account.fees &+ (scoped && paid.commissions.contains(where: { $0.accountId == id }) ? 0 : account.commissions ?? 0)
                let accountNet = accountEarned &+ accountCosts &+ account.other
                let earnedText = ctx.signed(accountEarned)
                let costsText = ctx.signed(accountCosts)
                accounts.append(ReportFigureRow(key: "account:\(id)", title: accountLabel(ctx, id), value: ctx.signed(accountNet),
                                                subtitle: "\(earnedLabel) \(earnedText) · \(costsLabel) \(costsText)", tone: accountNet < 0 ? .negative : .none))
            }
        }
        // What each holding paid, largest first: its symbol and the tax withheld under its name.
        var holdings: [ReportFigureRow] = []
        for (index, holding) in paid.byHolding.enumerated() {
            var parts: [String] = []
            if !holding.symbol.isEmpty && holding.symbol != holding.name { parts.append(AppLanguage.leftToRight(holding.symbol)) }
            if holding.tax != 0 { parts.append("\(tax) \(ctx.signed(holding.tax))") }
            holdings.append(ReportFigureRow(key: "\(index):\(holding.key)", title: holding.name.isEmpty ? holding.symbol : holding.name,
                                            value: ctx.signed(holding.dividends), subtitle: parts.isEmpty ? nil : parts.joined(separator: " · ")))
        }
        var note: String?
        if !paid.silent.isEmpty {
            let names = nameList(paid.silent.map { accountLabel(ctx, $0) })
            note = String(localized: "No income or costs reported: \(names).")
        }
        for a in paid.byAccount where (a.untied ?? 0) != 0 {
            rows.append(ReportFigureRow(key: "untied:" + a.accountId, title: String(localized: "Unattributed dividends"), value: ctx.money(a.untied ?? 0), subtitle: accountLabel(ctx,a.accountId)))
        }
        var dated = [String: [ReportFigureRow]]()
        for (i, month) in keys.enumerated() {
            dated[month] = lines.compactMap { line in
                let amount = line.values[i]
                return amount == 0 ? nil : ReportFigureRow(key: line.key, title: line.label, value: ctx.signed(amount), tone: HoldingsPage.tone(amount))
            }
        }
        return ReportInvestmentIncomeModel(monthRows: dated, securities: securityDetails(portfolio, ctx), tiles: tiles,
                                           reporting: !paid.reporting.isEmpty || (scoped && (!paid.commissions.isEmpty || tradedByMonth)), chart: chart,
                                           legend: series.map { ReportLegendItem(label: $0.label, color: $0.color) }, months: months, lines: rows,
                                           accounts: accounts, holdings: holdings, note: note)
    }

    /// Builds an Investments report's body from the engine's investments report; nil when no account with holdings is chosen.
    static func investmentsView(_ id: String, _ portfolio: Portfolio, _ ctx: ReportBudget, today: String) -> ReportBody? {
        guard !portfolio.accounts.isEmpty else { return nil }
        switch id {
        case "performance": return portfolio.months.isEmpty ? nil : .performance(performanceView(portfolio, ctx, today: today))
        case "allocation": return .allocation(allocationView(portfolio, ctx, today: today))
        case "investmentIncome": return .investmentIncome(investmentIncomeView(portfolio, ctx))
        default: return nil
        }
    }

    /// The overview's Investments card: what the holdings are worth, the gain over its months as
    /// the note, and their value by month. Nil when no account has holdings in these months.
    static func investmentsCard(_ portfolio: Portfolio, _ ctx: ReportBudget, current: String? = Dates.currentMonth) -> ReportOverviewCard? {
        guard !portfolio.accounts.isEmpty, !portfolio.months.isEmpty else { return nil }
        let keys = portfolio.months.map(\.month)
        let partial = partialIndex(keys, current: current)
        let values = portfolio.months.map(\.value)
        let gain = ctx.signed(portfolio.total.gain)
        let gainText = portfolio.total.rate.map { "\(gain) · \(rateText($0))" } ?? gain
        let gainLabel = String(localized: "Gain")
        let titles = keys.enumerated().map { $0.offset == partial ? soFar(monthName($0.element)) : monthName($0.element) }
        let series = ReportMiniSeries(label: String(localized: "Value"), color: 0, values: values, texts: values.map { ctx.money($0) })
        return ReportOverviewCard(id: "investments", figure: ctx.money(portfolio.total.end), negative: portfolio.total.end < 0,
                                  note: "\(gainLabel) \(gainText)", noteTone: HoldingsPage.tone(portfolio.total.gain),
                                  bars: ReportMiniBarsModel(labels: keys.map { monthAbbrev($0) }, series: [series], titles: titles,
                                                            short: [values.map { compactMoney(Double($0)) }], partial: partial))
    }

    /// Builds a report's body. Forecast has its own data and builder, and the Investments reports
    /// theirs (`investmentsView`); the balance sheet takes the investments report when the budget has holdings.
    static func reportView(_ id: String, _ data: ReportData, _ ctx: ReportBudget, _ scope: ReportScope, _ options: ReportOptions,
                           portfolio: Portfolio? = nil) -> ReportBody? {
        guard !data.months.isEmpty else { return nil }
        switch id {
        case "categories":
            return .categories(options.flat && options.group == nil ? flatCategoryView(data, ctx, today: scope.today)
                               : categoryView(data, ctx, group: options.group, today: scope.today))
        case "payees": return .payees(payeeView(data, ctx))
        case "trends": return .trends(overTimeView(data, ctx, byGroup: options.byGroup))
        case "calendar": return .calendar(calendarView(data, ctx, scope))
        case "incomeExpense": return .incomeExpense(incomeExpenseView(data, ctx, someCategories: scope.someCategories))
        case "income": return .income(incomeView(data, ctx))
        case "cashflow": return .cashflow(cashFlowView(data, ctx, someCategories: scope.someCategories))
        case "networth": return .networth(netWorthView(data, ctx, accounts: scope.accounts, portfolio: portfolio))
        case "balance": return .balance(balanceSheetView(data, ctx, accounts: scope.accounts, portfolio: portfolio, current: String(scope.today.prefix(7))))
        case "balances": return .balances(balancesView(data, ctx, accounts: scope.accounts, picked: options.chartAccounts))
        case "age": return .age(ageView(data))
        default: return nil
        }
    }

    // MARK: Overview

    /// The income card's sentence, from the months with any income or spending.
    static func incomeLead(_ months: [ReportMonth]) -> String {
        let active = months.filter { $0.income != 0 || $0.spending != 0 }
        if active.isEmpty { return String(localized: "Nothing earned or spent in these months.") }
        let income = Double(active.map(\.income).reportSum) / Double(active.count)
        let spending = Double(active.map(\.spending).reportSum) / Double(active.count)
        if abs(income - spending) < Swift.max(income, spending) * 0.02 { return String(localized: "On average, you're spending about what you make.") }
        return spending > income ? String(localized: "On average, you're spending more than you make.")
            : String(localized: "On average, you're spending less than you make.")
    }

    /// How far ahead the overview's Forecast card looks, in months.
    static let overviewMonthsAhead = 6

    /// The overview's Forecast card: the lowest balance the budget accounts reach in the months
    /// ahead and when, over the forecast's line, with the everyday spending the report suggests.
    static func forecastCard(_ data: ReportForecastData, _ ctx: ReportBudget, today: String) -> ReportOverviewCard {
        let months = overviewMonthsAhead
        let plan = forecastPlan(data, accounts: [], start: today, through: addMonths(day: today, months))
        let line = forecastLine(plan)
        var low = 0
        for (index, value) in line.enumerated() where value < line[low] { low = index }
        let lowest = line.indices.contains(low) ? line[low] : plan.opening
        let when = low == 0 ? String(localized: "today") : Money.date(plan.days[low])
        let chart = forecastView(data, ctx, accounts: [], months: months, start: today).chart
        return ReportOverviewCard(id: "forecast", figure: ctx.money(lowest), negative: lowest < 0,
                                  note: String(localized: "Lowest balance ahead") + " · " + when,
                                  line: chart.without([String(localized: "Known transactions only")]))
    }

    /// The Reports overview: a card for each report over the months given (six, on the Reports
    /// tab). Investments has its card when the investments report is given and has accounts, and
    /// Forecast when the forecast is given.
    static func overviewModel(_ data: ReportData, _ ctx: ReportBudget, current: String? = Dates.currentMonth, portfolio: Portfolio? = nil,
                              forecast: ReportForecastData? = nil, today: String = Dates.today) -> ReportOverviewModel? {
        guard let last = data.months.last else { return nil }
        let labels = data.months.map { monthAbbrev($0.month) }
        let partial = partialIndex(data.months.map(\.month), current: current)
        let titles = data.months.enumerated().map { $0.offset == partial ? soFar(monthName($0.element.month)) : monthName($0.element.month) }
        func mini(_ label: String, _ color: Int, _ values: [Int64], _ text: (Int64) -> String) -> ReportMiniSeries {
            ReportMiniSeries(label: label, color: color, values: values, texts: values.map(text))
        }
        func short(_ values: [Int64]) -> [String] { values.map { compactMoney(Double($0)) } }
        var cards: [ReportOverviewCard] = []

        // Spending: this month's, with the monthly average, over spending by month.
        let spent = data.months.map(\.spending)
        let average = ctx.money(roundDiv(spent.reportSum, spent.count))
        cards.append(ReportOverviewCard(
            id: "spending", figure: ctx.money(last.spending), note: String(localized: "avg \(average) a month"),
            bars: ReportMiniBarsModel(labels: labels, series: [mini(String(localized: "Spending"), 0, spent, ctx.money)], titles: titles,
                                      short: [short(spent)], partial: partial)))

        // Income: what was earned less what was spent over the months, over the two side by side.
        let kept = data.months.map(\.income).reportSum &- spent.reportSum
        cards.append(ReportOverviewCard(
            id: "income", figure: ctx.signed(kept), negative: kept < 0, note: incomeLead(data.months),
            bars: ReportMiniBarsModel(labels: labels, series: [
                mini(String(localized: "Income"), ReportColors.positive, data.months.map(\.income), ctx.money),
                mini(String(localized: "Spending"), 0, spent, ctx.money),
            ], titles: titles, partial: partial)))

        // Net worth: what it is now, with its change over the months, over net worth by month.
        let worth = data.months.map(\.netWorth)
        let change = last.netWorth &- openingNetWorth(data, ctx.accounts)
        let changeText = ctx.signed(change)
        cards.append(ReportOverviewCard(
            id: "networth", figure: ctx.money(last.netWorth), negative: last.netWorth < 0, note: String(localized: "\(changeText) in this period"),
            noteTone: change > 0 ? .positive : change < 0 ? .negative : .none,
            bars: ReportMiniBarsModel(labels: labels, series: [mini(String(localized: "Net worth"), 0, worth, ctx.money)], titles: titles,
                                      short: [short(worth)], partial: partial)))

        // Balance sheet: what is owned, with what is owed, as one bar split between them.
        let owed = ctx.money(last.debt)
        let owedLabel = String(localized: "Total liabilities")
        var parts: [ReportSpendRow] = []
        if last.assets > 0 {
            parts.append(ReportSpendRow(key: "assets", label: String(localized: "Assets"), valueText: ctx.money(last.assets), color: 0, weight: last.assets))
        }
        if last.debt > 0 {
            parts.append(ReportSpendRow(key: "debts", label: String(localized: "Debts"), valueText: owed, color: 1, weight: last.debt))
        }
        cards.append(ReportOverviewCard(id: "balance", figure: ctx.money(last.assets), negative: last.assets < 0, note: "\(owedLabel) \(owed)",
                                        parts: parts.isEmpty ? nil : parts))

        if let portfolio, let held = investmentsCard(portfolio, ctx, current: current) { cards.append(held) }
        if let forecast { cards.append(forecastCard(forecast, ctx, today: today)) }
        return ReportOverviewModel(cards: cards)
    }

    // MARK: Forecast

    static func parseForecast(_ json: JSON) -> ReportForecastData {
        func optional(_ value: JSON, _ key: String) -> String? {
            let text = value.text(key)
            return text.isEmpty ? nil : text
        }
        let a = json["ahead"]
        let payday = a["payday"].isNull ? nil : Int(a.long("payday"))
        let ahead = ReportForecastAhead(
            everyday: a.long("everyday"), suggested: a.long("suggested"), everydaySource: optional(a, "everydaySource") ?? "none",
            everydayTyped: a["everydayTyped"] == .bool(true), historyMonths: Int(a.long("historyMonths")), historySpending: a.long("historySpending"),
            covered: a.long("covered"), income: a.long("income"), incomeMonthly: a.long("incomeMonthly"), incomeSource: optional(a, "incomeSource") ?? "none",
            payday: payday.flatMap { (1...31).contains($0) ? $0 : nil }, paydayTyped: a["paydayTyped"] == .bool(true), wholeBudget: a["wholeBudget"] == .bool(true),
            planned: a.rows("planned").map { ReportPlannedEvent(date: $0.text("date"), amount: $0.long("amount"), categoryId: optional($0, "categoryId"),
                                                                kind: optional($0, "kind") ?? "bill", loanAccountId: optional($0, "loanAccountId"),
                                                                dueDate: optional($0, "dueDate"), count: max(1, Int($0.long("count")))) },
            change: a["change"].array.map(\.int))
        return ReportForecastData(
            balances: ReportAmounts(json: json["balances"]),
            events: json.rows("events").map { e in
                ReportForecastEvent(date: e.text("date"), amount: e.long("amount"), payee: e.text("payee"), accountId: e.text("accountId"),
                                    peerId: optional(e, "peerId"), categoryId: optional(e, "categoryId"), scheduleId: optional(e, "scheduleId"),
                                    invested: e["invested"] == .bool(true), spending: e.long("spending"),
                                    needsCategory: e["needsCategory"] == .bool(true), dueDate: optional(e, "dueDate"), count: max(1, Int(e.long("count"))))
            },
            recentSpending: json.long("recentSpending"),
            ahead: ahead,
            dueNow: json.rows("dueNow").map { d in
                ReportForecastDue(kind: d.text("kind"), scheduleId: optional(d, "scheduleId"), loanAccountId: optional(d, "loanAccountId"),
                                  payee: d.text("payee"), accountId: d.text("accountId"), categoryId: optional(d, "categoryId"), amount: d.long("amount"),
                                  dueDate: d.text("dueDate"), latest: d.text("latest"), count: max(1, Int(d.long("count"))), date: optional(d, "date"))
            },
            incomplete: json["incomplete"] == .bool(true))
    }

    static func forecastPlan(_ data: ReportForecastData, accounts: Set<String>, start: String, through: String) -> ReportForecastPlan {
        let ids = data.balances.keys.filter { chosen(accounts, $0) }
        let idSet = Set(ids)
        // Moves between two of the chosen accounts don't change their total.
        let events = data.events.filter { idSet.contains($0.accountId) && !($0.peerId.map(idSet.contains) ?? false) }
        let opening = ids.map { data.balances[$0] ?? 0 }.reportSum
        let days = days(from: start, through: through, limit: 2000)
        var byDay: [String: Int64] = [:]
        for event in events { byDay[event.date] = (byDay[event.date] ?? 0) &+ event.amount }
        var known = opening
        let knownLine = days.map { day -> Int64 in
            known = known &+ (byDay[day] ?? 0)
            return known
        }
        // Known and planned in date order, money in first on a day, as the engine orders each.
        let knownItems: [ReportForecastItem] = events.map { ReportForecastItem(date: $0.date, amount: $0.amount, event: $0) }
        let plannedItems: [ReportForecastItem] = data.ahead.planned.map { ReportForecastItem(date: $0.date, amount: $0.amount, planned: $0) }
        func before(_ a: (offset: Int, element: ReportForecastItem), _ b: (offset: Int, element: ReportForecastItem)) -> Bool {
            if a.element.date != b.element.date { return a.element.date < b.element.date }
            if a.element.amount != b.element.amount { return a.element.amount > b.element.amount }
            return a.offset < b.offset
        }
        let items = (knownItems + plannedItems).enumerated().sorted(by: before).map(\.element)
        var running = opening
        let balances = items.map { item -> Int64 in
            running = running &+ item.amount
            return running
        }
        return ReportForecastPlan(ids: ids, events: events, opening: opening, ahead: data.ahead, days: days, knownLine: knownLine,
                                  items: items, balances: balances)
    }

    /// The balance each day: the known one with what the forecast assumes added. With `monthly` of
    /// everyday spending other than the figures', the difference is spread over the days.
    static func forecastLine(_ plan: ReportForecastPlan, monthly: Int64? = nil) -> [Int64] {
        let change = plan.ahead.change
        let extra = Double((monthly ?? plan.ahead.everyday) &- plan.ahead.everyday) * 12 / 365
        return plan.knownLine.enumerated().map { i, value in
            value &+ (i < change.count ? change[i] : change.last ?? 0) &- jround(extra * Double(i))
        }
    }

    /// Where everyday spending comes from, in a sentence.
    static func everydayHelp(_ a: ReportForecastAhead, _ ctx: ReportBudget) -> String {
        let recent = ctx.money(a.historySpending)
        let covered = ctx.money(a.covered)
        let suggested = ctx.money(a.suggested)
        if a.everydayTyped { return String(localized: "Typed by you, and kept with the budget.") }
        switch (a.everydaySource, a.historyMonths) {
        case ("targets", _):
            return String(localized: "From your monthly targets, spread evenly over each day. Bills with a due day come on that day.")
        case ("both", 1):
            return String(localized: "From your monthly targets and last month's spending (\(recent)). Each month you record counts for more, until three.")
        case ("both", _):
            return String(localized: "From your monthly targets and your last 2 months of spending (\(recent) a month). Each month you record counts for more, until three.")
        case ("history", 1):
            return String(localized: "Last month's spending came to \(recent). Scheduled spending and bills from targets cover about \(covered) of it, which leaves \(suggested).")
        case ("history", 2):
            return String(localized: "Your last 2 months averaged \(recent) a month. Scheduled spending and bills from targets cover about \(covered) of it, which leaves \(suggested).")
        case ("history", _):
            return String(localized: "Your last 3 months averaged \(recent) a month. Scheduled spending and bills from targets cover about \(covered) of it, which leaves \(suggested).")
        default:
            // Some accounts only: nothing to type there, as the note under it says.
            return a.wholeBudget ? String(localized: "Type what you usually spend in a month, or set monthly targets, to see where your money is heading.") : ""
        }
    }

    /// Where the income comes from, and when it arrives.
    static func incomeHelp(_ a: ReportForecastAhead) -> String {
        let from = switch (a.incomeSource, a.historyMonths) {
        case ("expected", _): String(localized: "Your expected income, less what's already scheduled.")
        case ("history", 1): String(localized: "What came in last month, less what's already scheduled.")
        case ("history", 2): String(localized: "What came in over your last 2 months, less what's already scheduled.")
        case ("history", _): String(localized: "What came in over your last 3 months, less what's already scheduled.")
        default: a.wholeBudget ? String(localized: "Add the income you expect each month.") : ""
        }
        if a.incomeMonthly > 0 && a.income == 0 { return String(localized: "Your scheduled income covers it.") }
        if a.income == 0 { return from }
        let when = a.payday.map { String(localized: "It arrives on the \(Dates.ordinal($0)).") }
            ?? String(localized: "Spread over the month until you choose a payday.")
        return from + " " + when
    }

    static func forecastView(_ data: ReportForecastData, _ ctx: ReportBudget, accounts: Set<String>, months: Int, start: String) -> ReportForecastModel {
        let plan = forecastPlan(data, accounts: accounts, start: start, through: addMonths(day: start, months))
        let a = plan.ahead
        let monthly = a.everyday
        let line = forecastLine(plan)
        var low = 0
        for (index, value) in line.enumerated() where value < line[low] { low = index }
        let lowest = line.indices.contains(low) ? line[low] : plan.opening
        let end = line.last ?? plan.opening
        let knownIn = plan.events.filter { $0.amount > 0 }.map(\.amount).reportSum
        let knownOut = plan.events.filter { $0.amount < 0 }.map { -$0.amount }.reportSum
        var categoryName: [String: String] = [:]
        for category in ctx.categories { categoryName[category.id] = category.name }
        let forecast = String(localized: "Forecast")
        let knownOnly = String(localized: "Known transactions only")
        let today = String(localized: "Today")
        let chart = linesModel(label: String(localized: "Forecast balance of budget accounts for the next \(months) months", locale: .app), keys: plan.days, series: [
            ReportLineSeries(key: "forecast", label: forecast, color: 0, values: line.map { Double($0) }),
            ReportLineSeries(key: "known", label: knownOnly, color: 1, values: plan.knownLine.map { Double($0) }, dashed: true),
        ], format: { ctx.money(rounding: $0) }, axis: { compactMoney($0) }, unit: ctx.axisUnit,
           xTick: { day, index in index == 0 ? plainTick(today) : day.hasSuffix("-01") ? plainTick(monthAbbrev(day)) : nil },
           title: { Money.date($0) })
        let noPayee = String(localized: "No payee")
        let entered = " · " + String(localized: "entered")
        let rows = plan.items.enumerated().map { i, item -> ReportForecastRow in
            let title: String
            let other: String
            if let e = item.event {
                let peer = ctx.accountName(e.peerId)
                let unnamed = ctx.transferTitle(schedule: e.scheduleId, peer: e.peerId, from: e.accountId, amount: e.amount) ?? noPayee
                title = (e.payee.isEmpty ? unnamed : e.payee) + (e.scheduleId == nil ? entered : "")
                other = [ctx.accountName(e.accountId), e.peerId != nil ? String(localized: "Transfer: \(peer)")
                    : e.categoryId.map { categoryName[$0] ?? "" } ?? (e.needsCategory ? ReportMath.needsCategory : String(localized: "Unassigned"))]
                    .filter { !$0.isEmpty }.joined(separator: " · ")
            } else if let p = item.planned, p.kind == "loan" {
                title = ctx.accountName(p.loanAccountId) + " · " + String(localized: "planned loan payment")
                other = p.categoryId.map { categoryName[$0] ?? "" } ?? ""
            } else if let category = item.planned?.categoryId {
                title = (categoryName[category] ?? "") + " · " + String(localized: "target")
                other = String(localized: "From your target")
            } else {
                title = String(localized: "Income") + " · " + String(localized: "expected")
                other = String(localized: "Unassigned")
            }
            let key = item.event.map { "\($0.scheduleId ?? "null"):\($0.accountId)" } ?? (item.planned?.categoryId ?? "income")
            return ReportForecastRow(key: "\(i):\(item.date):\(key)", title: title,
                                     detail: [Money.date(item.date), other].filter { !$0.isEmpty }.joined(separator: " · "),
                                     amount: ctx.money(item.amount), amountPositive: item.amount >= 0, balance: ctx.money(plan.balances[i]),
                                     balanceNegative: plan.balances[i] < 0,
                                     due: (item.event?.dueDate ?? item.planned?.dueDate).map { dueLabel($0, item.event?.count ?? item.planned?.count ?? 1) },
                                     loanAccountId: item.planned.flatMap { $0.kind == "loan" ? $0.loanAccountId : nil })
        }
        // Due now, as the engine scoped it to the accounts asked for (either side of a transfer).
        let dueNow = data.dueNow.map { d -> ReportForecastDueRow in
            // Named as Coming up and the register name it: a transfer with no payee after its other end.
            let named = !d.payee.isEmpty ? d.payee : d.kind == "loan" ? ctx.accountName(d.loanAccountId)
                : ctx.transferTitle(schedule: d.scheduleId, from: d.accountId, amount: d.amount) ?? d.categoryId.map { categoryName[$0] ?? "" } ?? ""
            let counted = d.date.map { String(localized: "Counted on \(Money.date($0))") }
                ?? (d.amount > 0 ? String(localized: "Not counted until it's entered") : String(localized: "Not counted: the forecast ends today"))
            return ReportForecastDueRow(key: "\(d.kind):\(d.scheduleId ?? d.loanAccountId ?? ""):\(d.dueDate)", title: named.isEmpty ? noPayee : named,
                                        due: dueLabel(d.dueDate, d.count), amount: ctx.money(d.amount), amountPositive: d.amount >= 0, counted: counted)
        }
        let fromToday = ctx.signed(end &- plan.opening)
        let scheduledOrEntered = String(localized: "scheduled or entered")
        return ReportForecastModel(tiles: [
            ReportTile(label: today, value: ctx.money(plan.opening), note: String(localized: "in \(plan.ids.count) budget accounts", locale: .app)),
            ReportTile(label: String(localized: "Lowest point"), value: ctx.money(lowest), note: low == 0 ? String(localized: "today") : Money.date(plan.days[low]),
                       tone: lowest < 0 ? .negative : .none),
            ReportTile(label: String(localized: "In \(months) months", locale: .app), value: ctx.money(end), note: String(localized: "\(fromToday) from today"),
                       tone: end < 0 ? .negative : .none),
            ReportTile(label: String(localized: "Known money in"), value: ctx.money(knownIn), note: scheduledOrEntered),
            ReportTile(label: String(localized: "Known money out"), value: ctx.money(knownOut), note: scheduledOrEntered),
        ], chart: chart, legend: [ReportLegendItem(label: forecast, color: 0, line: true),
                                  ReportLegendItem(label: knownOnly, color: 1, line: true, dashed: true)],
           everyday: monthly, everydayText: ctx.money(monthly),
           suggestion: a.everydayTyped && monthly != a.suggested ? String(localized: "Use the suggested \(ctx.money(a.suggested))") : nil,
           help: everydayHelp(a, ctx),
           count: String(localized: "\(plan.items.count) transactions", locale: .app), rows: rows,
           income: a.incomeMonthly, incomeText: ctx.money(a.incomeMonthly), incomeHelp: incomeHelp(a), payday: a.payday, wholeBudget: a.wholeBudget,
           footnote: a.planned.isEmpty ? String(localized: "Balances here count known transactions only.")
               : String(localized: "Balances here count known transactions, and bills and income from your plan; not everyday spending."),
           expected: a.incomeSource == "expected" ? a.incomeMonthly : nil, dueNow: dueNow, incomplete: data.incomplete)
    }

    /// "due 2026-12-17", or "3 due since 2026-10-10" for several.
    static func dueLabel(_ date: String, _ count: Int) -> String {
        count > 1 ? String(localized: "\(count) due since \(Money.date(date))", locale: .app) : String(localized: "due \(Money.date(date))")
    }

    // MARK: The transactions behind a figure

    /// The order transactions were added in (date, then time added, then id), newest first as the register lists them.
    private static func newestFirst(_ entries: [ReportDrillEntry]) -> [ReportDrillEntry] {
        func before(_ a: ReportDrillEntry, _ b: ReportDrillEntry) -> Bool {
            if a.date != b.date { return a.date < b.date }
            let ac = a.transaction.text("createdAt")
            let bc = b.transaction.text("createdAt")
            if !ac.isEmpty || !bc.isEmpty { return ac < bc }
            return a.transaction.text("id") < b.transaction.text("id")
        }
        let sorted = entries.enumerated().sorted { x, y in
            before(x.element, y.element) || (!before(y.element, x.element) && x.offset < y.offset)
        }
        return sorted.reversed().map(\.element)
    }

    private static func drillRange(_ from: String, _ to: String, _ accounts: Set<String>) -> String {
        (from == to ? Money.date(from) : "\(Money.date(from)) – \(Money.date(to))") + (accounts.isEmpty ? "" : " · " + String(localized: "chosen accounts"))
    }

    private static func drillModel(_ entries: [ReportDrillEntry], _ ctx: ReportBudget, income: Bool, from: String, to: String,
                                   accounts: Set<String>, total: Int64) -> ReportDrillModel {
        let ordered = newestFirst(entries)
        let count = Set(entries.map { $0.transaction.text("id") }).count
        var records: [String: JSON] = [:]
        for entry in entries { records[entry.transaction.text("id")] = entry.transaction }
        return ReportDrillModel(
            range: drillRange(from, to, accounts), figureLabel: income ? String(localized: "Received") : String(localized: "Spent"),
            figure: ctx.money(total), count: "\(count)",
            average: count > 0 ? ctx.money(rounding: Double(total) / Double(count)) : "—",
            lines: ordered.map { e in
                ReportDrillLine(key: "\(e.transaction.text("id")):\(e.index)", transactionId: e.transaction.text("id"), payee: e.payee,
                                detail: [Money.date(e.date), e.account, e.category].filter { !$0.isEmpty }.joined(separator: " · "),
                                amount: ctx.money(e.amount), positive: e.amount > 0, subcategoryId: e.subcategoryId, counted: income ? e.amount : -e.amount)
            },
            records: records)
    }

    /// Lines from the engine's report details: spending is positive there, so lines show it as the register does (negative).
    /// A line with a subcategory (the details' `subcategoryId`, on every dimension) shows its path, "Food › Coffee".
    static func drillFromDetails(_ items: [JSON], _ budget: JSON, _ ctx: ReportBudget, from: String, to: String, accounts: Set<String>) -> ReportDrillModel {
        let children = SubcategoryIndex(budget: budget)
        let wanted = Set(items.map { $0.text("transactionId") })
        var records: [String: JSON] = [:]
        for transaction in budget.rows("transactions") where wanted.contains(transaction.text("id")) { records[transaction.text("id")] = transaction }
        let entries = items.enumerated().compactMap { i, part -> ReportDrillEntry? in
            guard let t = records[part.text("transactionId")] else { return nil }
            let account = part.text("accountId")
            let transfer = t.text("transferAccountId")
            let peer: String? = transfer.isEmpty ? nil : (account == t.text("accountId") ? transfer : t.text("accountId"))
            let categoryId = part.text("categoryId")
            let payee = part.text("payee")
            let category = categoryId == uncategorized ? needsCategory : (ctx.nameOf[categoryId] ?? String(localized: "Unassigned"))
            let child = part.text("subcategoryId").isEmpty ? nil : children.get(part.text("subcategoryId")).flatMap { $0.categoryId == categoryId ? $0 : nil }
            return ReportDrillEntry(transaction: t, index: i, date: part.text("date"),
                                    payee: peer.map { transferText(ctx.accountName($0)) } ?? (payee.isEmpty ? String(localized: "No payee") : payee),
                                    account: ctx.accountName(account),
                                    category: child.map { subcategoryPath(category, children.displayName($0)) } ?? category,
                                    amount: -part.long("amount"), subcategoryId: child?.id)
        }
        return drillModel(entries, ctx, income: false, from: from, to: to, accounts: accounts, total: items.map { $0.long("amount") }.reportSum)
    }

    /// The drill narrowed to a category's choice of lines: its figures worked out again from them.
    static func narrowed(_ model: ReportDrillModel, to choice: SubcategoryChoice, currency: String) -> ReportDrillModel {
        if choice == .all { return model }
        var out = model
        out.lines = model.lines.filter { choice.takes($0.subcategoryId) }
        let total = out.lines.map(\.counted).reportSum
        let count = Set(out.lines.map(\.transactionId)).count
        out.figure = Money.format(total, currency: currency)
        out.count = "\(count)"
        out.average = count > 0 ? Money.format(ReportMath.jround(Double(total) / Double(count)), currency: currency) : "—"
        return out
    }

    /// The rows of a `subcategoryBreakdown` answer, as the engine orders them (plain last); a shared name is numbered.
    static func subcategoryRows(_ json: JSON, _ ctx: ReportBudget) -> [ReportSubcategoryRow] {
        json["rows"].array.map { row in
            let id = row["subcategoryId"].isNull ? nil : row.text("subcategoryId")
            let ordinal = row.long("ordinal")
            let name = id == nil ? String(localized: "No subcategory") : ordinal > 1 ? "\(row.text("name")) (\(ordinal))" : row.text("name")
            return ReportSubcategoryRow(subcategoryId: id, name: name, archived: row.flag("archived"), amount: ctx.money(row.long("amount")),
                                        count: Int(row.long("transactionCount")), negative: row.long("amount") < 0)
        }
    }

    /// The breakdown request for `parent`'s Activity in `month` ("YYYY-MM"): every account, every category.
    static func activitySpendingRequest(parent: String, month: String) -> JSON {
        subcategoryRequest(from: month, to: month, accounts: [], categories: [], parent: parent)
    }

    /// `json` (`subcategoryBreakdown`) beside the month's `activity` for the same category.
    static func activitySpending(_ json: JSON, activity: Int64) -> ActivitySpending {
        let total = json.long("total")
        let rows = json["rows"].array.map { row in
            let id = row["subcategoryId"].isNull || row.text("subcategoryId").isEmpty ? nil : row.text("subcategoryId")
            let ordinal = row.long("ordinal")
            let name = id == nil ? String(localized: "No subcategory") : ordinal > 1 ? "\(row.text("name")) (\(ordinal))" : row.text("name")
            return ActivitySpending.Row(choice: id.map(SubcategoryChoice.child) ?? .plain, name: name, archived: row.flag("archived"), amount: row.long("amount"))
        }
        return ActivitySpending(total: total, rows: rows, excluded: activity + total)
    }

    /// The request a category drill's breakdown and its export are made from: the report's months, accounts and categories.
    static func subcategoryRequest(from: String, to: String, accounts: [String], categories: [String], parent: String,
                                   choice: SubcategoryChoice = .all) -> JSON {
        var request: JSON = ["from": .string(from), "to": .string(to), "accountIds": JSON(accounts), "categoryIds": JSON(categories),
                             "parentCategoryId": .string(parent)]
        if let selector = choice.selector { request["subcategory"] = selector }
        return request
    }

    /// A transfer as a drill line's payee: "Transfer: Savings".
    private static func transferText(_ account: String) -> String { String(localized: "Transfer: \(account)") }

    private static func leftUnassigned(_ t: JSON, _ s: JSON, splits: Int) -> Bool {
        if case .bool(let value) = s["unassigned"] { return value }
        let source = s["source"].isObject ? s["source"] : (splits == 1 && t["source"].isObject ? t["source"] : .null)
        let name = source.text("category_name")
        return name == "Inflow: Ready to Assign" || name == "Inflow: To be Budgeted" || t.text("payee") == "Reconciliation adjustment"
    }

    private static func startingBalance(_ t: JSON, _ splits: [JSON]) -> Bool {
        t.flag("startingBalance") && t.text("payee") == "Starting Balance" && t.text("transferAccountId").isEmpty && !splits.isEmpty &&
            splits.allSatisfy { $0.text("categoryId").isEmpty && $0["unassigned"] != .bool(false) && $0.text("transferAccountId").isEmpty }
    }

    /// Income from one source: money to Unassigned in budget accounts, transfers across the budget
    /// boundary signed from the budget side (the desktop's reportEntries with income set).
    /// The tracking accounts Reports counts as investments (investments::invested_accounts): those
    /// whose holdings have been valued, and those typed as an investment, retirement or other asset.
    /// Money moved between them and the budget is invested, neither spending nor income.
    static func investedAccounts(_ budget: JSON) -> Set<String> {
        let valued = Set(budget.rows("investments").filter { !$0["values"].array.isEmpty }.map { $0.text("accountId") })
        return Set(budget.rows("accounts").filter { a in
            let stated = a.text("accountType").isEmpty ? a["source"].text("type") : a.text("accountType")
            return !AccountTypes.onBudget(a) && (valued.contains(a.text("id")) || ["investment", "retirement", "otherAsset"].contains(stated))
        }.map { $0.text("id") })
    }

    /// Income from one source. Money taken out of an investment account is invested, not income, as in the figure.
    static func incomeDrill(_ budget: JSON, _ ctx: ReportBudget, payee: String, fromMonth: String, toMonth: String, accounts: Set<String>) -> ReportDrillModel {
        let from = firstDay(fromMonth)
        let to = lastDay(toMonth)
        func onBudget(_ id: String) -> Bool { ctx.accountsById[id]?.onBudget == true }
        let invested = investedAccounts(budget)
        let noPayee = String(localized: "No payee")
        let unassigned = String(localized: "Unassigned")
        var entries: [ReportDrillEntry] = []
        for t in budget.rows("transactions") {
            let date = t.text("date")
            if date < from || date > to { continue }
            let splits = t.rows("splits")
            let opening = startingBalance(t, splits)
            for (index, s) in splits.enumerated() {
                let splitTransfer = s.text("transferAccountId")
                let other = splitTransfer.isEmpty ? t.text("transferAccountId") : splitTransfer
                var amount = s.long("amount")
                var account = t.text("accountId")
                let splitPayee = s.text("payee")
                let effective = splitPayee.isEmpty ? t.text("payee") : splitPayee
                var shown = effective.isEmpty ? noPayee : effective
                if !other.isEmpty {
                    let fromBudget = onBudget(t.text("accountId"))
                    if fromBudget == onBudget(other) { continue }
                    if invested.contains(fromBudget ? other : t.text("accountId")) { continue }
                    if !fromBudget {
                        amount = -amount
                        account = other
                    }
                    shown = transferText(ctx.accountName(fromBudget ? other : t.text("accountId")))
                } else if !onBudget(t.text("accountId")) {
                    continue
                }
                if !accounts.isEmpty && !accounts.contains(account) { continue }
                if effective != payee { continue }
                let income = !opening && s.text("categoryId").isEmpty && (amount >= 0 || leftUnassigned(t, s, splits: splits.count))
                if !income { continue }
                entries.append(ReportDrillEntry(transaction: t, index: index, date: date, payee: shown, account: ctx.accountName(account),
                                                category: unassigned, amount: amount))
            }
        }
        return drillModel(entries, ctx, income: true, from: from, to: to, accounts: accounts, total: entries.map(\.amount).reportSum)
    }
}
