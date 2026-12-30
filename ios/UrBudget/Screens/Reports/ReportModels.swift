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
    /// The lines of a category it opens on; its page can choose others.
    var subcategory: SubcategoryChoice = .all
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
    /// The category opened on its subcategories, which the rows and slices then are.
    var category: String? = nil
    /// The categories among the rows that open on their subcategories; the others open their transactions.
    var deeper: Set<String> = []
    /// Every category on one ring, in place of the groups.
    var flat = false
    var tiles: [ReportTile]
    var slices: [ReportSlice]
    var centerValue: String
    var centerLabel: String
    var rows: [ReportBarRow]
    var help: String
    var changes: ReportChanges?
    /// An open category's months by subcategory, over a range of several.
    var months: ReportSubcategoryMonths? = nil
}

/// An open category's spending month by month, stacked by subcategory; a pinned month lists what
/// it was spent on, each row opening its transactions that month.
struct ReportSubcategoryMonths: Hashable, Sendable {
    var chart: ReportColumnModel
    var legend: [ReportLegendItem]
    var picked: [String: [ReportFigureRow]]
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

/// What a month's spending was made of, as its row under the chart draws it: `parts` in the chart's
/// colours along a bar `fraction` of the longest month's, `spoken` what the bar says, and `figures`
/// the parts written out, for the month picked.
struct ReportSpendingSplit: Hashable, Sendable {
    struct Part: Hashable, Sendable {
        var color: Int
        var value: Double
    }
    var parts: [Part]
    var fraction: Double
    var spoken: String
    var figures: [ReportReadout]
}

struct ReportOverTimeModel: Hashable, Sendable {
    var byGroup: Bool
    var tiles: [ReportTile]
    var chart: ReportColumnModel
    var legend: [ReportLegendItem]
    var rows: [ReportFigureRow]
    /// A pinned month's categories, largest first, each opening its transactions that month (as the desktop's Over time).
    var monthCategories: [String: [ReportFigureRow]] = [:]
    /// Each row's bar, by the row's key: the months', and their average's.
    var splits: [String: ReportSpendingSplit] = [:]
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
    /// Its share is of everything held above zero, as the engine's positions' shares are (the
    /// Investments reports), not of the balance sheet's total assets.
    var ofHeld = false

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
        // One account's return and share are the engine's; a slice of several adds their positions up first.
        let one = selected.count == 1 ? selected[0] : nil
        let rate: Double? = if let one { one.rate } else { cost.flatMap { cost in cost == 0 ? nil : gain.map { Double($0) / abs(Double(cost)) } } }
        return ReportMath.securityRows(identity.title, value: selected.map(\.value).reportSum, cost: cost, gain: gain, rate: rate,
                                       currency: budgetCurrency, basis: basis, label: basisLabel, weight: ofHeld ? one?.share : nil)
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
            let note = [String(localized: "Start \(start)"), String(localized: "Net Contributions \(put)"), String(localized: "Gain \(gain)")]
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
            ReportFigureRow(key: "__opening", title: String(localized: "Start"), value: money(figures.start)),
            ReportFigureRow(key: "__market", title: String(localized: "Market Change"), value: signed(figures.market)),
            ReportFigureRow(key: "__rest", title: String(localized: "Other Changes"), value: signed(figures.rest)),
            ReportFigureRow(key: "__networth", title: String(localized: "End"), value: money(figures.end), style: .total),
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

/// A report's own choices: the group or category drilled into, every category on one ring, by group or total,
/// the accounts on the chart.
struct ReportOptions: Hashable, Sendable {
    var group: String? = nil
    /// The category opened on its subcategories.
    var category: String? = nil
    var flat = false
    var byGroup = true
    var chartAccounts: [String: Int]? = nil
}

/// A line of the engine's balance sheet (`balanceSheet`): a whole account, or one part of an
/// investment account. Amounts read as the side reads them (what is owed is positive among the
/// debts); `start` is nil where what the account held then isn't known.
struct ReportSheetLine: Equatable, Sendable {
    /// The account's id, or "<account id>:<part>" for a part ("kind:Stocks", "cash", "accrued", "rest", "margin").
    var key: String
    var accountId: String
    /// The engine's section key ("cash", "Stocks", "Other investments", "creditCards"…).
    var section: String
    /// "whole", "kind", "cash", "accrued", "rest" or "margin".
    var part: String
    /// The day of the prices a part of the holdings comes from.
    var asOf: String? = nil
    var start: Int64?
    var end: Int64
}

/// A section's lines added up; its start is unknown when any line's is.
struct ReportSheetSection: Equatable, Sendable {
    var section: String
    var start: Int64?
    var end: Int64
}

/// How many months of the budget's spending its own cash covers: in tenths and in whole months,
/// and whether it is more than ten years.
struct ReportSheetCoverage: Equatable, Sendable {
    var tenths: Int64
    var months: Int64
    var moreThanTenYears: Bool
}

/// How the accounts with holdings changed, from the portfolio's figures: the accounts first valued
/// in the range (their value then counts as money put in), and their balances' own change on the
/// statement with how far it is from `put + gain`.
struct ReportSheetInvestments: Equatable, Sendable {
    var start: Int64
    var put: Int64
    var gain: Int64
    var end: Int64
    var firstTracked: [String]
    var balances: Int64
    var difference: Int64
}

/// The engine's balance sheet for a report's range: its lines by side, the sections they add up
/// to, the totals, the cash, how the accounts with holdings changed and the holdings themselves.
struct ReportSheet: Sendable {
    var from = ""
    var to = ""
    var assets: [ReportSheetLine] = []
    var debts: [ReportSheetLine] = []
    /// Accounts left out of net worth, whole.
    var apart: [ReportSheetLine] = []
    var assetSections: [ReportSheetSection] = []
    var debtSections: [ReportSheetSection] = []
    var assetsStart: Int64 = 0
    var assetsEnd: Int64 = 0
    var debtsStart: Int64 = 0
    var debtsEnd: Int64 = 0
    var netStart: Int64 = 0
    var netEnd: Int64 = 0
    /// Accounts spread over their parts whose start isn't known by part, and ones with holdings that couldn't be spread.
    var startUnknown: [String] = []
    var unsplit: [String] = []
    /// What stocks and funds did together, where a source started or stopped telling them apart.
    var stocksAndFunds: Int64? = nil
    /// An account is on the other side of zero from its type.
    var crossed = false
    var liquid: Int64 = 0
    var budgetCash: Int64 = 0
    var brokerCash: Int64 = 0
    var otherCash: Int64 = 0
    var showBroker = false
    var covered: ReportSheetCoverage? = nil
    /// How the accounts with holdings changed; nil without holdings.
    var investments: ReportSheetInvestments? = nil
    /// The holdings (portfolio keys, largest first) a section lists in place of its accounts' lines of a kind, by section key.
    var held: [String: [String]] = [:]
    /// The investments report over the accounts here with holdings.
    var portfolio: Portfolio? = nil
    /// Each account's start (its balance before the range and what it owed its broker then), by
    /// id: the engine's `byAccount`.
    var accountStarts: [String: Int64] = [:]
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
    /// What a certificate or a savings account should pay: nothing is entered or scheduled for it.
    var expected = false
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

/// A day of the forecast and its balance.
struct ReportForecastPoint: Equatable, Sendable {
    var date: String
    var balance: Int64
}

/// A line of Coming up, as the engine orders them: a known transaction or a bill or income from
/// the plan, with the accounts' balance after it (known and planned money only).
struct ReportForecastItem: Sendable {
    var date: String
    var amount: Int64
    var event: ReportForecastEvent?
    var planned: ReportPlannedEvent?
    var balance: Int64
}

/// The engine's forecast for the accounts asked for (reports/figures.rs `ForecastFigures`): their
/// balance today, known money in and out, the known and forecast balance each day from today,
/// the line's lowest day and end, and Coming up.
/// A certificate's or a savings account's money the forecast can't place: the account it pays into is closed.
struct ReportClosedPayout: Equatable, Sendable {
    var accountId: String
    var name: String
    var destination: String
}

struct ReportForecastData: Sendable {
    var balances: ReportAmounts
    var events: [ReportForecastEvent]
    var recentSpending: Int64
    var ahead = ReportForecastAhead()
    var dueNow: [ReportForecastDue] = []
    /// A planned loan couldn't be projected.
    var incomplete = false
    /// Money expected into an account that was closed, so it's missing from the balances: whose, and where to.
    var closedPayouts: [ReportClosedPayout] = []
    /// How many accounts these are: the budget accounts asked for, or every one when none were.
    var accountCount = 0
    var opening: Int64 = 0
    var knownIn: Int64 = 0
    var knownOut: Int64 = 0
    var known: [Int64] = []
    var line: [Int64] = []
    var lowest = ReportForecastPoint(date: "", balance: 0)
    var end: Int64 = 0
    var monthEnds: [ReportForecastPoint] = []
    var comingUp: [ReportForecastItem] = []
    /// What came in and went out each day before today, asked for with a first day (the planner's
    /// day by day).
    var pastDays: [ReportPastDay] = []
}

struct ReportPastDay: Hashable, Sendable {
    var date: String
    var moneyIn: Int64
    var moneyOut: Int64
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
    /// What is due now and not entered (B02).
    var dueNow: [ReportForecastDueRow] = []
    /// What the balances leave out, in words: a planned loan that couldn't be projected, and money
    /// that would go to a closed account.
    var missing: [String] = []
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
    /// The choice while it still holds for `parent`: a child gone or moved falls back to all of it.
    func current(in index: SubcategoryIndex, parent: String) -> SubcategoryChoice {
        if case .child(let id) = self, !index.children(parent).contains(where: { $0.id == id }) { return .all }
        return self
    }
    /// Whether `parent`'s drill lists its spending by subcategory: it can have them and has some (archived ones count).
    static func has(_ index: SubcategoryIndex, parent: String) -> Bool { index.canHaveChildren(parent) && !index.children(parent).isEmpty }
}

/// A category's breakdown over its transactions: the whole category's spending, and a row per
/// child, then its spending with none (`subcategoryId` nil).
struct ReportSubcategoryRows: Hashable, Sendable {
    var total: String
    var rows: [ReportSubcategoryRow]
}

struct ReportSubcategoryRow: Identifiable, Hashable, Sendable {
    var subcategoryId: String?
    var name: String
    var archived: Bool
    var amount: String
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
    /// What Activity counts that Spending leaves out (money moved to or from investments), signed
    /// as Activity: the engine's `excluded`.
    var excluded: Int64
    /// The category's own row beside its subcategories on Budget, as spending: its Activity less
    /// what the subcategories spent (the engine's `own`).
    var own: Int64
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
        let fold = data.figures.folds.groups
        for group in fold.parts.map(\.key) {
            // Each category keeps its place in the group, and its tint, from one period to the next.
            let order = groupOrder(ctx, group: group, reported: totals.keys)
            for (place, id) in order.enumerated() {
                guard let value = totals[id], value != 0 else { continue }
                ringed.append(Row(key: id, label: ctx.nameOf[id] ?? id, group: group, value: value, color: fold.color(of: group),
                                  tint: categoryTint(place, count: order.count)))
            }
        }
        let rows = ringed.reportSorted(descending: { $0.value })
        let f = data.figures
        let total = data.spending
        let most = Swift.max(1, rows.map(\.value).max() ?? 1)
        let top = f.biggestCategory.flatMap { id in rows.first { $0.key == id } }
        let tiles = [
            ReportTile(label: String(localized: "Spending"), value: ctx.money(total), note: spanNote(data)),
            averageTile(data, ctx),
            ReportTile(label: String(localized: "Top Category"), value: top?.label ?? "—",
                       note: top.map { "\(ctx.money($0.value)) · \(share($0.value, total))" }),
            ReportTile(label: String(localized: "Categories With Spending"), value: f.categoriesWithSpending.formatted(.number.locale(.app))),
        ]
        let deeper = opening(rows.map(\.key), f)
        return ReportCategoryModel(
            group: nil, deeper: deeper, flat: true, tiles: tiles,
            slices: ringed.filter { $0.value > 0 }.map {
                ReportSlice(key: $0.key, label: $0.label, value: $0.value, valueText: ctx.money($0.value), color: $0.color, tint: $0.tint)
            },
            centerValue: ctx.money(total), centerLabel: String(localized: "Spent"),
            rows: rows.map {
                ReportBarRow(key: $0.key, label: $0.label, valueText: ctx.money($0.value), detail: share($0.value, total), color: $0.color,
                             fraction: Double(Swift.max(0, $0.value)) / Double(most), drill: true,
                             note: [groupLabel($0.group), subcategoryCount($0.key, f)].compactMap { $0 }.joined(separator: " · "), tint: $0.tint)
            },
            help: categoriesHelp(deeper),
            changes: changesView(data, ctx, group: nil, flat: true, todayMonth: String(today.prefix(7))))
    }

    /// How many months the total is over; one month says nothing, its name being over the report.
    private static func spanNote(_ data: ReportData) -> String? {
        data.months.count == 1 ? nil : String(localized: "over \(Swift.max(1, data.months.count)) months", locale: .app)
    }

    /// How many months a monthly average is over, said only when that isn't the period's own count.
    private static func averageNote(_ data: ReportData) -> String? {
        let months = data.figures.averageMonths
        return months > 0 && months < data.months.count ? String(localized: "over \(months) months", locale: .app) : nil
    }

    /// "$1,200.00 a month", and over how many when that isn't the period's own count.
    private static func aMonth(_ amount: String, _ data: ReportData) -> String {
        [String(localized: "\(amount) a month"), averageNote(data)].compactMap { $0 }.joined(separator: " · ")
    }

    /// Beside the total: a longer period's monthly average, or one month's average a day (this
    /// month's, over the days so far), as the engine works them out. Within one group, that
    /// group's spending over the same months or days.
    private static func averageTile(_ data: ReportData, _ ctx: ReportBudget, group: String? = nil) -> ReportTile {
        let f = data.figures
        if data.months.count == 1 {
            let perDay: Int64?
            if let group { perDay = f.calendar.days > 0 ? f.averages.groupsPerDay[group] ?? 0 : nil } else { perDay = f.spendingPerDay }
            return ReportTile(label: String(localized: "Daily Average"), value: perDay.map { ctx.money($0) } ?? "—")
        }
        return ReportTile(label: String(localized: "Monthly Average"), value: ctx.money(group.map { f.averages.groups[$0] ?? 0 } ?? f.spendingPerMonth),
                          note: averageNote(data))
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
        let f = data.figures
        // Across groups, the engine's colours and Other (`folds`); within one, its categories' own.
        let fold = f.folds.groups
        let totals = group != nil ? totalsBy(data.categories, ctx, group: group) : f.groups
        struct Row { var key: String; var label: String; var value: Int64; var color: Int }
        let keys = group != nil ? totals.keys : fold.parts.map(\.key)
        let rows = keys.map { key in
            Row(key: key, label: group != nil ? (ctx.nameOf[key] ?? key) : groupLabel(key), value: totals[key] ?? 0,
                color: group != nil ? categoryColor(key) : fold.color(of: key))
        }.filter { $0.value != 0 }.reportSorted(descending: { $0.value })
        let total = group.map { f.groups[$0] ?? 0 } ?? data.spending
        let other = group != nil ? rows.filter { $0.color == ReportColors.other && $0.value > 0 }.map(\.value).reportSum : fold.other?.amount ?? 0
        // The ring keeps the budget's order, so each slice stays in its place from one period to the next; the list ranks them.
        let ringOrder = group != nil ? order : fold.parts.map(\.key)
        var slices = rows.filter { $0.color != ReportColors.other && $0.value > 0 }
            .sorted { (ringOrder.firstIndex(of: $0.key) ?? .max) < (ringOrder.firstIndex(of: $1.key) ?? .max) }
            .map { ReportSlice(key: $0.key, label: $0.label, value: $0.value, valueText: ctx.money($0.value), color: $0.color) }
        if other > 0 {
            slices.append(ReportSlice(key: "__other", label: String(localized: "Other"), value: other, valueText: ctx.money(other), color: ReportColors.other))
        }
        // Within a group its biggest category is the first of its list; across groups, the engine's.
        let top = group != nil ? rows.first : f.biggestGroup.flatMap { key in rows.first { $0.key == key } }
        let allShare = share(total, data.spending)
        let groupName = group.map(groupLabel)
        let tiles = [
            ReportTile(label: groupName.map { String(localized: "Spent in \($0)") } ?? String(localized: "Spending"), value: ctx.money(total),
                       note: group != nil ? String(localized: "\(allShare) of all spending") : spanNote(data)),
            averageTile(data, ctx, group: group),
            ReportTile(label: group != nil ? String(localized: "Top Category") : String(localized: "Top Group"), value: top?.label ?? "—",
                       note: top.map { "\(ctx.money($0.value)) · \(share($0.value, total))" }),
            ReportTile(label: group != nil ? String(localized: "Categories With Spending") : String(localized: "Groups With Spending"),
                       value: (group != nil ? rows.filter { $0.value > 0 }.count : f.groupsWithSpending).formatted(.number.locale(.app))),
        ]
        var colors: [String: Int] = [:]
        for row in rows { colors[row.key] = row.color }
        let deeper = group != nil ? opening(rows.map(\.key), f) : []
        var bars = barRows(rows.map { ($0.key, $0.label, $0.value) }, colors: { colors[$0] }, total: total, ctx, drill: true)
        if group != nil { for i in bars.indices { bars[i].note = subcategoryCount(bars[i].key, f) } }
        return ReportCategoryModel(
            group: group, deeper: deeper, tiles: tiles, slices: slices, centerValue: ctx.money(total), centerLabel: groupName ?? String(localized: "Spent"),
            rows: bars, help: categoriesHelp(group != nil ? deeper : nil),
            changes: changesView(data, ctx, group: group, todayMonth: String(today.prefix(7))))
    }

    /// The categories that open on their subcategories: some of their spending in the range is
    /// under one. Any other opens its transactions.
    static func opening(_ categories: [String], _ f: ReportFigures) -> Set<String> {
        Set(categories.filter { f.subcategories[$0]?.children.isEmpty == false })
    }

    /// How many subcategories a category's spending is under ("3 subcategories"); nil with none.
    static func subcategoryCount(_ category: String, _ f: ReportFigures) -> String? {
        let count = f.subcategories[category]?.children.count ?? 0
        return count > 0 ? String(localized: "\(count) subcategories", locale: .app) : nil
    }

    /// What a row of the list opens, `deeper` being the categories with subcategories (nil for groups), and how refunds count.
    private static func categoriesHelp(_ deeper: Set<String>?) -> String {
        let select = switch deeper {
        case nil: String(localized: "Select a group to see its categories.")
        case let deeper? where deeper.isEmpty: String(localized: "Select a category to see its transactions.")
        default: String(localized: "Select a category to see its subcategories, or its transactions when it has none.")
        }
        return select + " " + String(localized: "Refunds reduce spending, so a category can be negative. The ring shows only groups or categories with net spending; the total and list include refunds.")
    }

    /// A category opened: where its spending went by subcategory, as a group shows its categories.
    /// The rows, their months, averages and change are the report's own (`ReportSubcategories`).
    static func subcategoryView(_ data: ReportData, _ ctx: ReportBudget, category: String, group: String?, today: String) -> ReportCategoryModel {
        let f = data.figures
        let name = ctx.nameOf[category] ?? category
        let figures = f.subcategories[category] ?? ReportSubcategories()
        let total = data.categories[category] ?? 0
        let children = figures.children
        let plain = figures.rows.first { $0.id == nil }
        // The ring keeps the category's own order, so a slice stays in its place from one period to
        // the next: the coloured ones, Other, and No subcategory last. The list ranks them.
        let coloured = children.filter { $0.slot != nil }.sorted { ($0.slot ?? 0) < ($1.slot ?? 0) }
        var slices = coloured.map { ReportSlice(key: $0.key, label: $0.name, value: $0.amount, valueText: ctx.money($0.amount), color: $0.color) }
        if let other = figures.other {
            slices.append(ReportSlice(key: "__other", label: String(localized: "Other"), value: other.amount, valueText: ctx.money(other.amount), color: ReportColors.other))
        }
        if let plain { slices.append(ReportSlice(key: plain.key, label: plain.name, value: plain.amount, valueText: ctx.money(plain.amount), color: plain.color)) }
        let top = children.first { $0.amount > 0 }
        let allShare = share(total, data.spending)
        let average = data.months.count == 1
            ? ReportTile(label: String(localized: "Daily Average"), value: figures.averagePerDay.map { ctx.money($0) } ?? "—")
            : ReportTile(label: String(localized: "Monthly Average"), value: ctx.money(f.averages.categories[category] ?? 0), note: averageNote(data))
        var bars = barRows(figures.rows.map { ($0.key, $0.name, $0.amount) },
                           colors: { key in figures.rows.first { $0.key == key }?.color }, total: total, ctx, drill: true)
        for (i, row) in figures.rows.enumerated() where row.archived { bars[i].note = String(localized: "Archived") }
        return ReportCategoryModel(
            group: group, category: category,
            tiles: [
                ReportTile(label: String(localized: "Spent in \(name)"), value: ctx.money(total), note: String(localized: "\(allShare) of all spending")),
                average,
                ReportTile(label: String(localized: "Top Subcategory"), value: top?.name ?? "—",
                           note: top.map { "\(ctx.money($0.amount)) · \(share($0.amount, total))" }),
                ReportTile(label: String(localized: "Subcategories With Spending"), value: children.count { $0.amount > 0 }.formatted(.number.locale(.app))),
            ],
            slices: slices.filter { $0.value > 0 }, centerValue: ctx.money(total), centerLabel: name, rows: bars,
            help: String(localized: "Select a subcategory to see its transactions.") + " "
                + String(localized: "Refunds reduce spending, so a subcategory can be negative. The ring shows only those with net spending; the total and list include refunds."),
            changes: f.changes.map { changes in
                changesModel(changes, figures.rows.compactMap { row in row.change.map { (row.key, row.name, $0) } }, ctx, todayMonth: String(today.prefix(7)))
            },
            months: data.months.count > 1 && !figures.rows.isEmpty ? subcategoryMonths(data, ctx, category: category, name: name, figures, coloured: coloured) : nil)
    }

    private static func subcategoryMonths(_ data: ReportData, _ ctx: ReportBudget, category: String, name: String, _ figures: ReportSubcategories,
                                          coloured: [ReportSubcategories.Row]) -> ReportSubcategoryMonths {
        let keys = data.months.map(\.month)
        func values(_ months: [Int64]) -> [Double] { keys.indices.map { Double($0 < months.count ? months[$0] : 0) } }
        // As the ring orders them, so a colour is in the same place on both.
        var series = coloured.map { ReportColumnSeries(key: $0.key, label: $0.name, color: $0.color, values: values($0.months)) }
        if let other = figures.other {
            series.append(ReportColumnSeries(key: "__other", label: String(localized: "Other"), color: ReportColors.other, values: values(other.months)))
        }
        if let plain = figures.rows.first(where: { $0.id == nil }) {
            series.append(ReportColumnSeries(key: plain.key, label: plain.name, color: plain.color, values: values(plain.months)))
        }
        series = series.filter { $0.values.contains { $0 != 0 } }
        let average = data.figures.averages.categories[category] ?? 0
        let chart = columnModel(label: String(localized: "Spending by Month"), keys: keys, series: series,
                                format: { ctx.money(rounding: $0) }, axis: moneyAxis, unit: ctx.axisUnit,
                                average: (String(localized: "Average"), Double(average)))
        var picked: [String: [ReportFigureRow]] = [:]
        for (i, month) in data.months.enumerated() {
            let spent = figures.rows.map { (row: $0, value: i < $0.months.count ? $0.months[i] : 0) }.filter { $0.value != 0 }.reportSorted(descending: { $0.value })
            // No shares once a refund makes the month's figures signed, as Over time's.
            let signed = spent.contains { $0.value < 0 }
            let total = month.categories[category] ?? 0
            picked[month.month] = spent.map { row, value in
                ReportFigureRow(key: row.key, title: row.name, value: ctx.money(value), subtitle: signed ? nil : share(value, total),
                                tone: value < 0 ? .positive : .none,
                                drill: ReportDrillTarget(title: name, dimension: "category", key: category, from: firstDay(month.month), to: lastDay(month.month),
                                                         subcategory: row.choice))
            }
        }
        return ReportSubcategoryMonths(chart: chart, legend: series.map { ReportLegendItem(label: $0.label, color: $0.color) }, picked: picked)
    }

    /// The last month of the range against the average of the months before it, as the engine
    /// compares them; nil with nothing to compare against.
    static func changesView(_ data: ReportData, _ ctx: ReportBudget, group: String?, flat: Bool = false, todayMonth: String) -> ReportChanges? {
        guard let changes = data.figures.changes else { return nil }
        let picked: [(key: String, value: ReportChange)] = group == nil && !flat
            ? changes.groups.map { ($0.key, $0.value) }
            : changes.categories.filter { group == nil || ctx.groupOf[$0.key] == group }.map { ($0.key, $0.value) }
        let named = picked.sorted { $0.key < $1.key }.map { key, row in
            (key, group != nil || flat ? (ctx.nameOf[key] ?? key) : groupLabel(key), row)
        }
        return changesModel(changes, named, ctx, todayMonth: todayMonth)
    }

    /// The ten rows that changed the most, of groups, categories or a category's subcategories.
    private static func changesModel(_ changes: ReportChangesFigures, _ named: [(key: String, label: String, value: ReportChange)], _ ctx: ReportBudget,
                                     todayMonth: String) -> ReportChanges {
        struct Row { var key: String; var label: String; var value: Int64; var detail: String }
        let rows = named.map { key, label, row -> Row in
            let averageText = ctx.money(row.average)
            return Row(key: key, label: label, value: row.change, detail: String(localized: "avg \(averageText)"))
        }.reportSorted(descending: { $0.value.magnitude }).prefix(10)
        let most = Swift.max(1, rows.map { Int64(clamping: $0.value.magnitude) }.max() ?? 1)
        let partial = changes.month == todayMonth
        let name = monthName(changes.month)
        let earlierCount = changes.months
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
        let f = data.figures
        let total = data.spending
        let count = data.transactionCount
        let positive = all.filter { $0.amount > 0 }
        let positiveTotal = f.payeeSpending
        let refunds = f.payeeRefunds
        let top = positive.first
        let (big, rest) = foldPayees(positive) { $0.amount }
        let restTotal = rest.map(\.amount).reportSum
        func average(_ p: ReportPayeeSpend) -> String {
            let amount = ctx.money(p.average)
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
            ReportTile(label: String(localized: "Top Payee"), value: top.map { $0.name.isEmpty ? noPayee : $0.name } ?? "—",
                       note: top.map { "\(ctx.money($0.amount)) · \(shown($0.amount))" }),
            ReportTile(label: String(localized: "Average per Transaction"), value: f.averagePerTransaction.map { ctx.money($0) } ?? "—",
                       note: transactions(count)),
            ReportTile(label: String(localized: "Top 5 Payees"), value: share(f.topFivePayees, positiveTotal),
                       note: String(localized: "of spending shown")),
        ]
        let map = big.map { p in
            ReportTreemapItem(key: p.name, label: p.name.isEmpty ? noPayee : p.name, value: p.amount, valueText: ctx.money(p.amount),
                              detail: shown(p.amount), more: "\(transactions(p.count)) · \(average(p))", level: levels.level(p.amount),
                              color: groupOf(p).map(f.folds.groups.color) ?? ReportColors.other)
        }
        let rows = all.map { p in
            ReportPayeeRow(key: p.name, name: p.name, label: p.name.isEmpty ? noPayee : p.name, amountText: ctx.money(p.amount),
                           detail: "\(share(p.amount, total)) · \(transactions(p.count)) · \(average(p))")
        }
        let tilesNote = String(localized: "Bigger tiles, more spent")
        let help = String(localized: "Tap a payee for its figures, and again for its transactions. Tiles show payees with net spending, in the color of the group most of it went to; the total and table include refunds.")
        let refundsText = ctx.money(refunds)
        let morePayees = String(localized: "\(rest.count) more payees", locale: .app)
        return ReportPayeeModel(
            tiles: tiles, title: rest.isEmpty ? String(localized: "Where your money goes") : String(localized: "Top \(big.count) payees", locale: .app),
            aside: rest.isEmpty ? tilesNote : "\(shown(positiveTotal &- restTotal)) · \(tilesNote)",
            map: map,
            help: help + (refunds > 0 ? " " + String(localized: "Net refunds of \(refundsText) at other payees reduce the total.") : ""),
            more: rest.isEmpty ? nil : "\(morePayees) · \(ctx.money(restTotal))",
            rows: rows,
            legend: f.folds.groups.parts.filter { groups.contains($0.key) }
                .map { ReportLegendItem(label: groupLabel($0.key), color: $0.slot ?? ReportColors.other) })
    }

    /// The trend tile: the later half of the months against the earlier half, as the engine compares them.
    /// More spent is the red tone, less the green, by the engine's `direction`; none without a rate.
    static func trendTile(_ trend: ReportTrend?) -> ReportTile {
        let change = trend?.change
        let half = trend?.months ?? 0
        let tone: ReportTone = change == nil ? .none : trend?.direction == "up" ? .negative : trend?.direction == "down" ? .positive : .none
        return ReportTile(label: String(localized: "Trend"),
                          value: change.map { AppLanguage.leftToRight("\($0 >= 0 ? "+" : "")\(fixed(Double($0) / 1000, 0))%") } ?? "—",
                          note: half > 0 ? String(localized: "last \(half) months against the \(half) before", locale: .app)
                              : String(localized: "needs two months or more"),
                          tone: tone)
    }

    static func overTimeView(_ data: ReportData, _ ctx: ReportBudget, byGroup: Bool) -> ReportOverTimeModel {
        let keys = data.months.map(\.month)
        let f = data.figures
        // The groups with a colour, then Other, as the engine folds them (`folds`): only Other
        // folds, so a group named like another series (even "Needs a category") keeps its own.
        let fold = f.folds.groups
        let parts = fold.parts.filter { $0.slot != nil } + (fold.other.map { [$0] } ?? [])
        let series = parts.map { part in
            ReportColumnSeries(key: part.key, label: part.slot == nil ? String(localized: "Other") : groupLabel(part.key),
                               color: part.slot ?? ReportColors.other,
                               values: keys.indices.map { Double($0 < part.months.count ? part.months[$0] : 0) })
        }
        let averages = Dictionary(parts.map { ($0.key, $0.average) }, uniquingKeysWith: { first, _ in first })
        let shown = series.filter { $0.values.contains { $0 != 0 } }
        let totals = data.months.map(\.spending)
        let average = f.spendingPerMonth
        // The engine's highest month, and its lowest of the finished ones (the month in progress, or
        // one still to come, would win with whatever little it has so far).
        let highest = f.highestMonth.flatMap { month in data.months.first { $0.month == month } }
        let lowest = f.lowestMonth.flatMap { month in data.months.first { $0.month == month } }
        let chart = columnModel(label: byGroup ? String(localized: "Spending by month, stacked by category group") : String(localized: "Spending by Month"),
                                keys: keys,
                                series: byGroup ? shown
                                    : [ReportColumnSeries(key: "total", label: String(localized: "Spending"), color: 0, values: totals.map { Double($0) })],
                                format: { ctx.money(rounding: $0) }, axis: moneyAxis, unit: ctx.axisUnit,
                                average: (String(localized: "Average"), Double(average)))
        var rows = data.months.map { ReportFigureRow(key: $0.month, title: monthName($0.month, short: true), value: ctx.money($0.spending)) }
        rows.append(ReportFigureRow(key: "__average", title: String(localized: "Average"), value: ctx.money(average), style: .total))
        // Each month as a bar in the chart's colours, as long as its spending beside the longest
        // month's: the groups' figures in words made a paragraph of every row.
        func made(of value: (ReportColumnSeries) -> Double) -> [(series: ReportColumnSeries, value: Double)] {
            chart.series.map { ($0, value($0)) }.filter { $0.1 != 0 }
        }
        func length(_ parts: [(series: ReportColumnSeries, value: Double)]) -> Double { parts.reduce(0) { $0 + Swift.max(0, $1.value) } }
        var bars = data.months.indices.map { i in (key: data.months[i].month, parts: made { $0.values[i] }) }
        bars.append((key: "__average", parts: made { Double(byGroup ? averages[$0.key] ?? 0 : average) }))
        let longest = bars.map { length($0.parts) }.max() ?? 0
        var splits: [String: ReportSpendingSplit] = [:]
        for row in bars where length(row.parts) > 0 {
            splits[row.key] = ReportSpendingSplit(
                parts: row.parts.filter { $0.value > 0 }.map { ReportSpendingSplit.Part(color: $0.series.color, value: $0.value) },
                fraction: length(row.parts) / longest,
                spoken: byGroup ? row.parts.map { "\($0.series.label) \(ctx.money(rounding: $0.value))" }.joined(separator: " · ") : "",
                figures: byGroup ? row.parts.map { ReportReadout(label: $0.series.label, value: ctx.money(rounding: $0.value), color: $0.series.color) } : [])
        }
        return ReportOverTimeModel(byGroup: byGroup, tiles: [
            ReportTile(label: String(localized: "Monthly Average"), value: ctx.money(average), note: averageNote(data)),
            ReportTile(label: String(localized: "Highest Month"), value: highest.map { ctx.money($0.spending) } ?? "—",
                       note: highest.map { monthName($0.month) }),
            ReportTile(label: String(localized: "Lowest Month"), value: lowest.map { ctx.money($0.spending) } ?? "—",
                       note: lowest.map { monthName($0.month) }),
            trendTile(f.trend),
        ], chart: chart, legend: byGroup ? shown.map { ReportLegendItem(label: $0.label, color: $0.color) } : [], rows: rows,
           monthCategories: Dictionary(data.months.map { ($0.month, overTimeMonthCategories($0, ctx)) }, uniquingKeysWith: { first, _ in first }),
           splits: splits)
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

    /// The days the heat map draws: the engine's first through last (the range's days up to today,
    /// the earliest 3,700 of them).
    static func calendarDays(_ calendar: ReportCalendarFigures) -> [String] {
        guard let from = calendar.from, let to = calendar.to else { return [] }
        return days(from: from, through: to, limit: 3700)
    }

    /// The engine's weekday averages (Sunday first) read from the week's first day.
    static func weekdayAverages(_ sundayFirst: [Int64], weekStart: Int) -> [Int64] {
        (0..<7).map { i in sundayFirst.indices.contains((i + weekStart) % 7) ? sundayFirst[(i + weekStart) % 7] : 0 }
    }

    static func calendarView(_ data: ReportData, _ ctx: ReportBudget, _ scope: ReportScope) -> ReportCalendarModel {
        let values = data.days
        let figures = data.figures.calendar
        let days = calendarDays(figures)
        func spentOn(_ day: String) -> Int64 { values[day] ?? 0 }
        let weekdays = (0..<7).map { ($0 + scope.weekStart) % 7 }
        let byWeekday = weekdayAverages(figures.weekdays, weekStart: scope.weekStart)
        let top = byWeekday.firstIndex(of: byWeekday.max() ?? 0) ?? 0
        func dayTitle(_ day: String) -> String { "\(weekdayName(jsWeekday(day))) \(Money.date(day))" }
        let noSpend = figures.noSpendDays
        let ofDays = String(localized: "of \(figures.days) days", locale: .app)
        let topAverage = ctx.money(byWeekday[top])
        let tiles = [
            ReportTile(label: String(localized: "Daily Average"), value: figures.average.map { ctx.money($0) } ?? "—"),
            ReportTile(label: String(localized: "No-Spend Days"), value: "\(noSpend)", note: "\(ofDays) · \(share(Int64(noSpend), Int64(figures.days)))"),
            ReportTile(label: String(localized: "Highest-Spending Day"), value: figures.biggestDay.map { ctx.money($0.amount) } ?? "—",
                       note: figures.biggestDay.map { Money.date($0.date) }),
            ReportTile(label: String(localized: "Highest-Spending Weekday"), value: figures.biggestDay == nil ? "—" : weekdayName(weekdays[top]),
                       note: figures.biggestDay == nil ? nil : String(localized: "\(topAverage) on average")),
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
                                       xTick: { key, _ in plainTick(weekdayName(Int(key) ?? 0, short: true)) }, title: { weekdayName(Int($0) ?? 0) },
                                       opensOn: figures.biggestDay == nil ? nil : top)
        let biggest = figures.biggestDays.map { day in
            ReportFigureRow(key: day.date, title: Money.date(day.date), value: ctx.money(day.amount), subtitle: weekdayName(jsWeekday(day.date), short: true),
                            drill: ReportDrillTarget(title: dayTitle(day.date), dimension: "day", key: day.date, from: day.date, to: day.date))
        }
        return ReportCalendarModel(tiles: tiles, heat: heat, weekdays: weekdayChart, biggest: biggest)
    }

    /// Income against spending, the surplus and its rate, month by month.
    static func incomeExpenseView(_ data: ReportData, _ ctx: ReportBudget, someCategories: Bool) -> ReportIncomeExpenseModel {
        let keys = data.months.map(\.month)
        let f = data.figures
        let net = data.months.map(\.netIncome)
        let kept = f.netIncome
        // The engine's rates are thousandths of a percent; shown to a tenth.
        let rates: [Double?] = data.months.map { $0.surplusRate.map { Double(jround(Double($0) / 100)) / 10 } }
        let cumulative = data.months.map(\.runningNetIncome)
        let saved = f.surplusMonths
        let rateText = f.surplusRate.map { AppLanguage.leftToRight("\(fixed(Double($0) / 1000, 1))%") } ?? "—"
        let format: (Double) -> String = { ctx.money(rounding: $0) }
        let percent: (Double) -> String = { AppLanguage.leftToRight("\(jsNumber($0))%") }
        let income = String(localized: "Income")
        let spending = String(localized: "Spending")
        let surplus = String(localized: "Budget Surplus")
        let surplusRate = String(localized: "Surplus Rate")
        var bestNote: String?
        if let best = f.bestMonth {
            let name = monthName(best)
            bestNote = String(localized: "best: \(name)")
        }
        let tiles = [
            ReportTile(label: income, value: ctx.money(data.income), note: aMonth(ctx.money(f.incomePerMonth), data)),
            ReportTile(label: spending, value: ctx.money(data.spending), note: aMonth(ctx.money(f.spendingPerMonth), data)),
            ReportTile(label: surplus, value: ctx.money(kept), note: aMonth(ctx.signed(f.surplusPerMonth), data), tone: kept < 0 ? .negative : kept > 0 ? .positive : .none),
            ReportTile(label: surplusRate, value: rateText, note: String(localized: "surplus as a share of income")),
            ReportTile(label: String(localized: "Surplus Months"), value: String(localized: "\(saved) of \(data.months.count)", locale: .app),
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
                                         series: [ReportLineSeries(key: "surplus", label: String(localized: "Cumulative Surplus"), color: 2,
                                                                   values: cumulative.map { Double($0) })],
                                         format: format, axis: moneyAxis, unit: ctx.axisUnit)
        /// A row over the range: its engine total, and the engine's average a month.
        func totalRow(_ key: String, _ title: String, _ sum: Int64, _ perMonth: Int64?, _ style: ReportRowStyle, expand: String? = nil,
                      tone: Bool = false) -> ReportFigureRow {
            let average = ctx.money(perMonth ?? 0)
            return ReportFigureRow(key: key, title: title, value: ctx.money(sum), subtitle: String(localized: "avg \(average) a month"),
                                   tone: tone && sum < 0 ? .negative : .none, style: style, expand: expand)
        }
        let sources = data.incomeSources.entries.reportSorted(descending: { $0.value })
        // Each group the engine has spending in, a month in it with spending, and its categories, largest first.
        let groupRows = f.folds.groups.parts.map(\.key).filter { group in data.months.contains { ($0.groups[group] ?? 0) != 0 } }
        var table: [ReportFigureRow] = [ReportFigureRow(key: "__income", title: income, style: .section)]
        for source in sources {
            table.append(totalRow("in:\(source.key)", source.key.isEmpty ? String(localized: "No payee") : source.key, source.value,
                                  f.averages.incomeSources[source.key], .plain))
        }
        table.append(totalRow("__totalIncome", String(localized: "Total Income"), data.income, f.incomePerMonth, .total, tone: true))
        table.append(ReportFigureRow(key: "__spending", title: spending, style: .section))
        for group in groupRows {
            table.append(totalRow("g:\(group)", groupLabel(group), f.groups[group] ?? 0, f.averages.groups[group], .group, expand: group))
        }
        table.append(totalRow("__totalSpending", String(localized: "Total Spending"), data.spending, f.spendingPerMonth, .total, tone: true))
        table.append(totalRow("__surplus", surplus, kept, f.surplusPerMonth, .net, tone: true))
        table.append(ReportFigureRow(key: "__rate", title: surplusRate, value: rateText, tone: kept < 0 && data.income > 0 ? .negative : .none, style: .net))
        var children: [String: [ReportFigureRow]] = [:]
        for group in groupRows {
            let ids = data.categories.entries.filter { ctx.groupOf[$0.key] == group }.reportSorted(descending: { $0.value })
            children[group] = ids.map { totalRow("c:\($0.key)", ctx.nameOf[$0.key] ?? $0.key, $0.value, f.averages.categories[$0.key], .child) }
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
        let noPayee = String(localized: "No payee")
        let f = data.figures
        // The sources above zero, largest first, the first seven coloured and the rest as Other,
        // as the engine folds them (`folds`); those at or below zero are listed apart.
        let fold = f.folds.incomeSources
        let label = { (key: String) in key.isEmpty ? noPayee : key }
        let positive = fold.parts.map { (key: $0.key, label: label($0.key), value: $0.amount) }
        let negative = data.incomeSources.entries.filter { $0.value < 0 }.map { (key: $0.key, label: label($0.key), value: $0.value) }
            .reportSorted(ascending: { $0.value })
        let coloured = fold.parts.map {
            ReportSlice(key: $0.key, label: label($0.key), value: $0.amount, valueText: ctx.money($0.amount), color: $0.slot ?? ReportColors.other)
        }
        let others = fold.other.map {
            [ReportSlice(key: "__other", label: String(localized: "Other sources"), value: $0.amount, valueText: ctx.money($0.amount), color: ReportColors.other)]
        } ?? []
        let total = f.incomeReceived
        let months = Dictionary((fold.parts + (fold.other.map { [$0] } ?? [])).map { ($0.key, $0.months) }, uniquingKeysWith: { first, _ in first })
        let folded = coloured.filter { $0.color != ReportColors.other } + others
        let series = folded.map { slice in
            ReportColumnSeries(key: slice.key, label: slice.label, color: slice.color, values: data.months.indices.map { i in
                Double(months[slice.key].flatMap { i < $0.count ? $0[i] : nil } ?? 0)
            })
        }
        let top = f.biggestSource.flatMap { key in positive.first { $0.key == key } }
        let takenText = ctx.money(f.incomeTakenOut)
        let withIncome = f.incomeMonths
        let tiles = [
            ReportTile(label: String(localized: "Income"), value: ctx.money(data.income),
                       note: negative.isEmpty ? String(localized: "from \(positive.count) sources", locale: .app) : String(localized: "after \(takenText) taken out")),
            ReportTile(label: String(localized: "Monthly Average"), value: ctx.money(f.incomePerMonth), note: averageNote(data)),
            ReportTile(label: String(localized: "Top Income Source"), value: top?.label ?? "—", note: top.map { "\(ctx.money($0.value)) · \(share($0.value, total))" }),
            ReportTile(label: String(localized: "Months With Income"), value: String(localized: "\(withIncome) of \(data.months.count)", locale: .app)),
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
            let average = ctx.money(f.averages.incomeSources[s.key] ?? 0)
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
        let f = data.figures
        let inflow = data.months.map(\.inflow)
        let outflow = data.months.map(\.outflow)
        let net = data.months.map(\.netFlow)
        let cumulative = data.months.map(\.runningNetFlow)
        let totalIn = f.inflow
        let totalOut = f.outflow
        let format: (Double) -> String = { ctx.money(rounding: $0) }
        let moneyIn = String(localized: "Cash In")
        let moneyOut = String(localized: "Cash Out")
        let netFlow = String(localized: "Net Cash Flow")
        let chart = columnModel(label: String(localized: "Money into budget accounts above the line, money out below, with the net as a line"), keys: keys, series: [
            ReportColumnSeries(key: "in", label: moneyIn, color: 0, values: inflow.map { Double($0) }),
            ReportColumnSeries(key: "out", label: moneyOut, color: 1, values: outflow.map { -Double($0) }),
        ], format: format, axis: moneyAxis, unit: ctx.axisUnit, line: ReportLineOverlay(label: netFlow, color: ReportColors.line, values: net.map { Double($0) }))
        var months = keys.enumerated().map { i, m -> ReportFigureRow in
            let monthIn = ctx.money(inflow[i])
            let monthOut = ctx.money(outflow[i])
            let runningTotal = ctx.money(cumulative[i])
            return ReportFigureRow(key: m, title: monthName(m, short: true), value: ctx.money(net[i]),
                                   subtitle: String(localized: "In \(monthIn) · Out \(monthOut) · Cumulative \(runningTotal)"),
                                   tone: net[i] < 0 ? .negative : .none)
        }
        let averageIn = ctx.money(f.inflowPerMonth)
        let averageOut = ctx.money(f.outflowPerMonth)
        months.append(ReportFigureRow(key: "__average", title: String(localized: "Average"), value: ctx.money(f.netFlowPerMonth),
                                      subtitle: [String(localized: "In \(averageIn) · Out \(averageOut)"), averageNote(data)].compactMap { $0 }.joined(separator: " · "),
                                      style: .total))
        let blackMonths = f.flowMonths
        return ReportCashFlowModel(tiles: [
            ReportTile(label: moneyIn, value: ctx.money(totalIn), note: aMonth(averageIn, data)),
            ReportTile(label: moneyOut, value: ctx.money(totalOut), note: aMonth(averageOut, data)),
            ReportTile(label: netFlow, value: ctx.money(f.netFlow), tone: f.netFlow < 0 ? .negative : f.netFlow > 0 ? .positive : .none),
            ReportTile(label: String(localized: "Cash-Positive Months"), value: String(localized: "\(blackMonths) of \(keys.count)", locale: .app)),
        ], chart: chart, legend: [ReportLegendItem(label: moneyIn, color: 0), ReportLegendItem(label: moneyOut, color: 1),
                                  ReportLegendItem(label: netFlow, color: ReportColors.line, line: true)],
           running: linesModel(label: String(localized: "Net cash flow added up month by month"), keys: keys,
                               series: [ReportLineSeries(key: "running", label: String(localized: "Cumulative Net Flow"), color: 2, values: cumulative.map { Double($0) })],
                               format: format, axis: moneyAxis, unit: ctx.axisUnit),
           months: months,
           help: String(localized: "Account movements across your budget boundary, including credit-card purchases and transfers to tracking accounts. Card payments, other transfers between budget accounts and starting balances are excluded. Split inflows and outflows may be netted; these are account movements rather than gross category splits.") +
            (someCategories ? " " + String(localized: "Income stays included; spending reflects the chosen categories.") : ""))
    }

    /// "1,000.00 → 1,250.00": a balance then and now (the arrow points the reading way in Arabic).
    static func fromTo(_ start: String, _ end: String) -> String { String(localized: "\(start) → \(end)") }

    static func netWorthView(_ data: ReportData, _ ctx: ReportBudget, accounts: Set<String>, portfolio: Portfolio? = nil) -> ReportNetWorthModel {
        let keys = data.months.map(\.month)
        let first = data.months[0]
        let last = data.months[data.months.count - 1]
        let f = data.figures
        let shownAccounts = ctx.accounts.filter { chosen(accounts, $0.id) }
        let opening = f.openingNetWorth
        let change = f.netWorthChange
        let monthly = data.months.map(\.netWorthChange)
        var ranges: [String: ReportAccountRange] = [:]
        for range in f.accountsRange { ranges[range.accountId] = range }
        let format: (Double) -> String = { ctx.money(rounding: $0) }
        let startDate = Money.date(firstDay(first.month))
        let endDate = Money.date(lastDay(last.month))
        let netWorth = String(localized: "Net Worth")
        let assets = String(localized: "Assets")
        let debts = String(localized: "Debts")
        let grew = String(localized: "Grew")
        let shrank = String(localized: "Shrank")
        var rows = shownAccounts.compactMap { a -> ReportFigureRow? in
            guard let range = ranges[a.id] else { return nil }
            let title = a.name + (a.archived ? " · " + String(localized: "closed") : "") + (a.inNetWorth ? "" : " · " + String(localized: "not in net worth"))
            return ReportFigureRow(key: a.id, title: title, value: ctx.money(range.change), subtitle: fromTo(ctx.money(range.start), ctx.money(range.end)),
                                   tone: range.change < 0 ? .negative : .none)
        }
        rows.append(ReportFigureRow(key: "__networth", title: netWorth, value: ctx.money(change),
                                    subtitle: fromTo(ctx.money(opening), ctx.money(last.netWorth)), style: .total))
        let percent = f.netWorthChangeRate.map { " · " + AppLanguage.leftToRight("\($0 >= 0 ? "+" : "")\(fixed(Double($0) / 1000, 1))%") } ?? ""
        let lastName = monthName(last.month)
        let firstName = monthName(first.month)
        let debtShare = share(last.debt, last.assets)
        var tiles = [
            ReportTile(label: netWorth, value: ctx.money(last.netWorth), note: String(localized: "end of \(lastName)")),
            ReportTile(label: String(localized: "Change"), value: ctx.signed(change), note: String(localized: "since \(firstName) began") + percent,
                       tone: change < 0 ? .negative : change > 0 ? .positive : .none),
            ReportTile(label: assets, value: ctx.money(last.assets)),
            ReportTile(label: debts, value: ctx.money(last.debt), note: last.assets > 0 ? String(localized: "\(debtShare) of assets") : nil),
        ]
        // Where a month has a market figure, each month's change is what markets did and everything
        // else (saving, debt paid down, revalued assets): the two add up to the change.
        let markets = data.months.map(\.market)
        let others = data.months.map(\.otherChange)
        let changeSeries: [ReportColumnSeries]
        let changeLegend: [ReportLegendItem]
        if markets.contains(where: { $0 != 0 }) {
            let marketsLabel = String(localized: "Market Change")
            let othersLabel = String(localized: "Other Changes")
            let fromMarkets = f.market
            var note: String?
            if let marketShare = f.marketShare {
                let part = AppLanguage.leftToRight("\(fixed(Double(marketShare) / 1000, 1))%")
                note = String(localized: "\(part) of the change")
            }
            tiles.append(ReportTile(label: marketsLabel, value: ctx.signed(fromMarkets), note: note,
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
            let previous = index == 0 ? data.openingAccounts : data.months[index - 1].accounts
            result.months[month.month] = ReportNetWorthMonth(start: index == 0 ? opening : data.months[index - 1].netWorth, market: month.market,
                                                             rest: others[index],
                                                             end: month.netWorth, from: shownAccounts.map { previous[$0.id] ?? 0 },
                                                             to: shownAccounts.map { month.accounts[$0.id] ?? 0 })
        }
        // Performance is worked out when its link is opened, for the accounts these figures count.
        if let portfolio, !portfolio.months.isEmpty, !portfolio.accounts.isEmpty, let from = keys.first, let to = keys.last {
            result.performance = ReportPerformanceScope(from: from, to: to, accounts: performanceAccounts(portfolio))
        }
        return result
    }

    /// The cash at a broker by currency ("796.50 USD · 1,500.00 SAR"), when any of it is in a
    /// currency other than the budget's; nil otherwise.
    static func cashByCurrency(_ cash: [PortfolioCash], currency: String) -> String? {
        guard cash.contains(where: { $0.currency.uppercased() != currency.uppercased() }) else { return nil }
        return cash.map { part in
            part.amount.map { HoldingsPage.ownText($0, code: part.currency) } ?? Money.format(part.value, currency: currency)
        }.joined(separator: " · ")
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

    /// The engine's balance sheet, named in the app's language. What is owned is grouped by what the
    /// money is in, what is owed by account type, and the totals are the accounts' own. When the
    /// range ends in the `current` month, the investment sections list today's holdings, and the
    /// cash at a broker says what it is in, by currency, when any of it isn't in the budget's.
    static func balanceSheetView(_ sheet: ReportSheet, _ ctx: ReportBudget, current: String? = Dates.currentMonth) -> ReportBalanceSheetModel {
        let closed = " · " + String(localized: "closed")
        let today = sheet.to == current
        let portfolio = sheet.portfolio
        func name(_ id: String) -> String { ctx.accountName(id) }
        func title(_ id: String) -> String { name(id) + (ctx.accountsById[id]?.archived == true ? closed : "") }
        func cashLine(_ id: String) -> String? {
            guard today, let account = portfolio?.accounts.first(where: { $0.accountId == id }) else { return nil }
            return cashByCurrency(account.cash, currency: ctx.currency)
        }
        // A line's title, and a line under it for the cash at a broker.
        func named(_ line: ReportSheetLine) -> (title: String, line: String?) {
            switch line.part {
            case "cash":
                let accountName = name(line.accountId)
                return (String(localized: "Cash at \(accountName)"), cashLine(line.accountId))
            case "accrued":
                let accountName = name(line.accountId)
                return (String(localized: "Accrued income at \(accountName)"), nil)
            case "rest":
                let pricesDate = Money.date(line.asOf ?? "")
                return (title(line.accountId) + " · " + String(localized: "Activity Since \(pricesDate)"), nil)
            case "margin":
                let accountName = name(line.accountId)
                return (String(localized: "Margin loan at \(accountName)"), cashLine(line.accountId))
            default:
                return (title(line.accountId), nil)
            }
        }
        let totalAssets = sheet.assetsEnd
        let totalDebts = sheet.debtsEnd
        // The list's own colour fills every bar (series-1 for what you own, series-2 for what you owe).
        func bars(_ sections: [ReportSheetSection], of total: Int64) -> [ReportBarRow] {
            let rows = sections.map { (key: $0.section, label: sectionName($0.section), value: $0.end) }.filter { $0.value != 0 }
            let showShares = total > 0 && !rows.contains { $0.value < 0 }
            return barRows(rows, colors: { _ in nil }, total: showShares ? total : nil, ctx, drill: false)
        }
        // A row whose start isn't known says only its share of what is owned, or of what is owed.
        func subtitle(_ start: Int64?, _ end: Int64, _ of: Int64?, owed: Bool = false) -> String? {
            guard let start else {
                guard let of else { return nil }
                let part = share(end, of)
                return owed ? String(localized: "\(part) of debts") : String(localized: "\(part) of assets")
            }
            let from = ctx.money(start)
            let change = ctx.money(end &- start)
            return String(localized: "From \(from) · Change \(change)") + (of.map { " · \(share(end, $0))" } ?? "")
        }
        // A line's own words over its figures: the cash at a broker by currency.
        func lineSubtitle(_ words: String?, _ line: ReportSheetLine, _ of: Int64, owed: Bool) -> String? {
            let figures = [words, subtitle(line.start, line.end, of, owed: owed)].compactMap { $0 }
            return figures.isEmpty ? nil : figures.joined(separator: "\n")
        }
        // Today's holdings a section lists in place of its accounts' lines of a kind, each under its
        // name with its instrument, symbol, own-currency amount and (with two accounts or more
        // holding investments) its accounts.
        let holdingsByKey = Dictionary((portfolio?.holdings ?? []).map { ($0.key, $0) }, uniquingKeysWith: { first, _ in first })
        let several = Set((portfolio?.holdings ?? []).flatMap { $0.accounts }).count > 1
        func heldRows(_ section: String) -> [ReportFigureRow] {
            (sheet.held[section] ?? []).enumerated().compactMap { index, key -> ReportFigureRow? in
                guard let holding = holdingsByKey[key] else { return nil }
                let title = holding.name.isEmpty ? holding.symbol : holding.name
                var said: [String] = []
                // The section already says what a holding with no kind is.
                if !unknownKind(holding.group), let what = instrumentText(holding) { said.append(what) }
                if let symbol = shownSymbol(holding.symbol, title: title) { said.append(symbol) }
                if let own = HoldingsPage.ownAmount(holding.amount, code: holding.currency, budget: ctx.currency) { said.append(own) }
                if several { said.append(nameList(holding.accounts.map(name))) }
                return ReportFigureRow(key: "h:\(index):\(holding.key)", title: title, value: ctx.money(holding.value),
                                       subtitle: said.isEmpty ? nil : said.joined(separator: " · "), style: .child, fold: "fold:\(section)", security: holding.key)
            }
        }
        var statement: [ReportFigureRow] = []
        func part(_ heading: String, _ sections: [ReportSheetSection], _ lines: [ReportSheetLine], _ totalLabel: String, start totalStart: Int64,
                  end total: Int64, owed: Bool = false) {
            statement.append(ReportFigureRow(key: "h:\(heading)", title: heading, style: .section))
            let scale = ReportSheetScale(sections.map(\.end))
            for section in sections {
                statement.append(ReportFigureRow(key: "s:\(heading):\(section.section)", title: sectionName(section.section), value: ctx.money(section.end),
                                                 subtitle: subtitle(section.start, section.end, total, owed: owed), style: .group,
                                                 bar: Double(section.end) / scale.span, barOrigin: scale.zero, barColor: owed ? 1 : 0))
                // Today's holdings stand in for the accounts' lines of their kinds, and fold when there are many.
                let holdings = heldRows(section.section)
                statement += holdings
                for line in lines where line.section == section.section && (holdings.isEmpty || line.part != "kind") {
                    let words = named(line)
                    statement.append(ReportFigureRow(key: line.key, title: words.title, value: ctx.money(line.end),
                                                     subtitle: lineSubtitle(words.line, line, total, owed: owed), style: .child))
                }
            }
            if lines.isEmpty { statement.append(ReportFigureRow(key: "n:\(heading)", title: String(localized: "None"), style: .muted)) }
            statement.append(ReportFigureRow(key: "t:\(heading)", title: totalLabel, value: ctx.money(total), subtitle: subtitle(totalStart, total, nil), style: .total))
        }
        let totalAssetsLabel = String(localized: "Total Assets")
        let totalDebtsLabel = String(localized: "Total Debts")
        let netWorth = String(localized: "Net Worth")
        part(String(localized: "Assets"), sheet.assetSections, sheet.assets, totalAssetsLabel, start: sheet.assetsStart, end: totalAssets)
        part(String(localized: "Debts"), sheet.debtSections, sheet.debts, totalDebtsLabel, start: sheet.debtsStart, end: totalDebts, owed: true)
        let netEnd = sheet.netEnd
        statement.append(ReportFigureRow(key: "__net", title: netWorth, value: ctx.money(netEnd), subtitle: subtitle(sheet.netStart, netEnd, nil),
                                         tone: netEnd < 0 ? .negative : .none, style: .net))
        if !sheet.apart.isEmpty {
            statement.append(ReportFigureRow(key: "h:apart", title: String(localized: "Excluded From Net Worth"), style: .section))
            for line in sheet.apart {
                // Under their own heading, not a group's: rows of their own, not a group's.
                statement.append(ReportFigureRow(key: "x:\(line.accountId)", title: "\(name(line.accountId)) · \(sectionName(line.section).lowercased())",
                                                 value: ctx.money(line.end), subtitle: subtitle(line.start, line.end, nil)))
            }
        }
        let periodChange = ctx.signed(netEnd &- sheet.netStart)
        let endDate = Money.date(lastDay(sheet.to))
        let netText = ctx.money(netEnd)
        let startDate = Money.date(firstDay(sheet.from))
        let firstName = monthName(sheet.from)
        let lastName = monthName(sheet.to)
        var help = String(localized: "Balances at the start of \(firstName) and the end of \(lastName). Set an account's type, or leave it out of net worth, in its settings.")
        if sheet.crossed { help += " " + String(localized: "Accounts below zero count as owed and loans or cards above zero as owned, whatever their type.") }
        if !sheet.startUnknown.isEmpty {
            // With what each was worth then: the totals have it, and no line by type does.
            let names = nameList(sheet.startUnknown.map { id in name(id) + (sheet.accountStarts[id].map { " (\(ctx.money($0)))" } ?? "") })
            help += " " + String(localized: "Start and change not shown by type, because what was held then isn't kept: \(names).")
        }
        if !sheet.unsplit.isEmpty {
            let names = nameList(sheet.unsplit.map(name))
            help += " " + String(localized: "Not broken down, because what was held then isn't kept: \(names).")
        }
        if let change = sheet.stocksAndFunds {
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
        ], ownTotal: ctx.money(totalAssets), own: bars(sheet.assetSections, of: totalAssets),
           oweTotal: ctx.money(totalDebts), owe: totalDebts > 0 ? bars(sheet.debtSections, of: totalDebts) : [],
           statementAside: String(localized: "Net worth on \(endDate): \(netText)"),
           dates: String(localized: "Balances on \(startDate) and \(endDate)"), statement: statement, help: help)
        // The cash on hand (the Cash and bank section, so the cash at brokers too), and how many
        // months of the budget's spending in these months its own cash would last.
        var cashRows = [ReportFigureRow(key: "budget", title: String(localized: "Budget Cash"), value: ctx.money(sheet.budgetCash))]
        if sheet.showBroker { cashRows.append(ReportFigureRow(key: "broker", title: String(localized: "Broker Cash"), value: ctx.money(sheet.brokerCash))) }
        if sheet.otherCash != 0 { cashRows.append(ReportFigureRow(key: "other", title: String(localized: "Other Cash"), value: ctx.money(sheet.otherCash))) }
        result.cash = ReportFigureCard(title: String(localized: "Cash"), figure: ctx.money(sheet.liquid), tone: sheet.liquid < 0 ? .negative : .none,
                                       rows: cashRows, footnote: coverageText(sheet.covered))
        // By account: each account that owns something, with its lines under it, and the holdings
        // themselves in place of its lines of a kind where its section lists them.
        var accounts: [String] = []
        for line in sheet.assets where !accounts.contains(line.accountId) { accounts.append(line.accountId) }
        let byAccount = Dictionary(grouping: sheet.assets, by: \.accountId)
        func ends(_ id: String) -> Int64 { (byAccount[id] ?? []).map(\.end).reportSum }
        var positions: [String: [String: [ReportFigureRow]]] = [:]
        // The section each listed holding stands in, as the engine lists them (`held`).
        var heldIn: [String: String] = [:]
        for (section, keys) in sheet.held { for key in keys { heldIn[key] = section } }
        if today, let portfolio {
            for holding in portfolio.holdings {
                guard let section = heldIn[holding.key] else { continue }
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
        let accountScale = ReportSheetScale(accounts.map(ends))
        result.byAccount = Array(statement.prefix(1))
        for id in accounts {
            let lines = byAccount[id] ?? []
            let end = ends(id)
            result.byAccount.append(ReportFigureRow(key: "group:" + id, title: title(id), value: ctx.money(end),
                subtitle: subtitle(sheet.accountStarts[id], end, totalAssets), style: .group, bar: Double(end) / accountScale.span, barOrigin: accountScale.zero))
            for line in lines {
                if line.part == "kind", let securities = positions[id]?[line.section] {
                    result.byAccount += securities
                } else {
                    result.byAccount.append(ReportFigureRow(key: line.key, title: sectionName(line.section), value: ctx.money(line.end),
                        subtitle: named(line).line ?? subtitle(line.start, line.end, totalAssets), style: .child))
                }
            }
        }
        result.byAccount += statement.drop(while: { $0.style != .total })
        if let portfolio, let change = sheet.investments {
            result.performance = ReportPerformanceScope(from: sheet.from, to: sheet.to, accounts: performanceAccounts(portfolio))
            // Worded as the Performance report words them, the end the total of the rest.
            let rows = [
                ReportFigureRow(key: "start", title: String(localized: "Start"), value: ctx.money(change.start)),
                ReportFigureRow(key: "put", title: String(localized: "Net Contributions"), value: ctx.signed(change.put)),
                ReportFigureRow(key: "gain", title: String(localized: "Gain"), value: ctx.signed(change.gain), tone: HoldingsPage.tone(change.gain)),
                ReportFigureRow(key: "end", title: String(localized: "End"), value: ctx.money(change.end), style: .total)
            ]
            // What needs saying about them goes in one footnote: the accounts first tracked in these
            // months, and how far their balances' own change is from the start, put in and gain.
            var notes: [String] = []
            if !change.firstTracked.isEmpty {
                let names = nameList(change.firstTracked.map { accountLabel(ctx, $0) })
                notes.append(String(localized: "First valued in this period, with that value counted as net contributions: \(names)."))
            }
            if change.difference != 0 {
                let balances = ctx.signed(change.balances)
                let difference = ctx.signed(change.difference)
                notes.append(String(localized: "In the statement their balances changed by \(balances), a difference of \(difference)."))
            }
            let moved = change.end &- change.start
            result.investmentChange = ReportFigureCard(title: String(localized: "Investment Change"), figure: ctx.signed(moved), tone: HoldingsPage.tone(moved),
                                                       rows: rows, footnote: notes.isEmpty ? nil : notes.joined(separator: " "))
            if today { result.securities = securityDetails(portfolio, ctx, assets: totalAssets) }
        }
        return result
    }

    /// Accounts that can be charted: chosen, with balances in the range, closed ones only if they held money.
    static func balanceAccounts(_ data: ReportData, _ ctx: ReportBudget, accounts: Set<String>) -> [ReportAccount] {
        guard !data.months.isEmpty else { return [] }
        let shown = Set(data.figures.accountsRange.filter { !$0.idle }.map(\.accountId))
        return ctx.accounts.filter { chosen(accounts, $0.id) && shown.contains($0.id) }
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
        var ranges: [String: ReportAccountRange] = [:]
        for range in data.figures.accountsRange { ranges[range.accountId] = range }
        let stats = eligible.compactMap { a in ranges[a.id].map { (account: a, range: $0) } }
        let mover = data.figures.biggestMover.flatMap { id in stats.first { $0.account.id == id } }
        let chart = shown.isEmpty ? nil : linesModel(
            label: String(localized: "Balance of each chosen account at the end of each month"), keys: keys,
            series: shown.map { a in ReportLineSeries(key: a.id, label: a.name, color: chosen[a.id] ?? 0, values: values(a.id).map { Double($0) }) },
            format: { ctx.money(rounding: $0) }, axis: moneyAxis, unit: ctx.axisUnit)
        let firstName = monthName(keys[0])
        var moverNote: String?
        if let mover {
            let moved = ctx.signed(mover.range.change)
            moverNote = String(localized: "\(moved) since \(firstName) began")
        }
        let closed = " · " + String(localized: "closed")
        let rows = stats.map { s -> ReportFigureRow in
            let start = ctx.money(s.range.start)
            let change = ctx.money(s.range.change)
            let low = ctx.money(s.range.low)
            let high = ctx.money(s.range.high)
            return ReportFigureRow(key: s.account.id, title: s.account.name + (s.account.archived ? closed : ""), value: ctx.money(s.range.end),
                                   subtitle: String(localized: "Start \(start) · Change \(change) · Lowest \(low) · Highest \(high)"),
                                   tone: s.range.change < 0 ? .negative : .none)
        }
        return ReportBalancesModel(tiles: [
            ReportTile(label: String(localized: "Accounts Shown"), value: String(localized: "\(shown.count) of \(eligible.count)", locale: .app),
                       note: String(localized: "up to 8 at a time")),
            ReportTile(label: String(localized: "Combined Balance"), value: ctx.money(shown.map { last.accounts[$0.id] ?? 0 }.reportSum)),
            ReportTile(label: String(localized: "Largest Change"), value: mover?.account.name ?? "—", note: moverNote),
        ], chips: eligible.map { a in ReportAccountChip(id: a.id, name: a.name, slot: chosen[a.id], enabled: chosen[a.id] != nil || shown.count < 8) },
           chosen: chosen, chart: chart, legend: shown.map { ReportLegendItem(label: $0.name, color: chosen[$0.id] ?? 0, line: true) },
           rows: rows)
    }

    static func ageView(_ data: ReportData) -> ReportAgeModel {
        let keys = data.months.map(\.month)
        let values: [Int64?] = keys.map { data.ageOfMoneyByMonth[$0] ?? nil }
        let age = data.figures.cashAge
        let changed = age.change != nil
        let delta = age.change ?? 0
        // "+3 days" or "-3 days", the sign kept with the number.
        let lost = -delta
        let deltaText = delta >= 0 ? String(localized: "+\(delta) days", locale: .app) : String(localized: "-\(lost) days", locale: .app)
        let cashAge = String(localized: "Cash Age")
        return ReportAgeModel(tiles: [
            ReportTile(label: cashAge, value: daysText(data.ageOfMoney)),
            ReportTile(label: String(localized: "Change"), value: changed ? deltaText : "—", note: changed ? String(localized: "over these months") : nil,
                       tone: changed ? (delta >= 0 ? .positive : .negative) : .none),
            ReportTile(label: String(localized: "Highest"), value: age.highest.map { daysText($0) } ?? "—"),
            ReportTile(label: String(localized: "Lowest"), value: age.lowest.map { daysText($0) } ?? "—"),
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

    /// How many months of the budget's spending its cash would last, as the engine works it out,
    /// said under the cash: one decimal under ten months, whole months up to ten years, and no more
    /// than that past them. Nothing where the engine has nothing to say.
    static func coverageText(_ covered: ReportSheetCoverage?) -> String? {
        guard let covered else { return nil }
        if covered.moreThanTenYears { return String(localized: "Budget cash covers more than 10 years of budget spending.") }
        if covered.tenths < 100 && covered.tenths % 10 != 0 {
            let count = AppLanguage.leftToRight(fixed(Double(covered.tenths) / 10, 1))
            return String(localized: "Budget cash covers \(count) months of budget spending.")
        }
        // Let the catalog choose the plural form for whole months.
        let whole = covered.months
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

    /// What the engine's `allocation.kinds` calls the holdings no source gave a kind for.
    static let otherInvestmentsKey = "Other investments"

    /// The key a holding or a part of one is grouped under on Allocation's ring split `by` "kind",
    /// "type" or "currency": the engine's key for the ring's slice, so a pick lists its holdings.
    /// Holdings no source gave a kind are one part, as on the balance sheet.
    static func allocationKey(_ by: String, kind: String, instrument: String, currency: String) -> String {
        switch by {
        case "currency": return currency
        case "type": return instrument.isEmpty ? kind : instrument
        default: return unknownKind(kind) ? otherInvestmentsKey : kind
        }
    }

    /// The accounts a link to Performance asks for: those the investments report counted, and
    /// those it couldn't (so the page says why), never none.
    private static func performanceAccounts(_ portfolio: Portfolio) -> [String] {
        Array(Set(portfolio.accounts.map(\.accountId) + portfolio.unfilled)).sorted()
    }

    static func securityRows(_ title: String, value: Int64, cost: Int64?, gain: Int64?, rate: Double?,
                             currency: String, basis: Int64, label: String, weight: Double? = nil) -> [ReportFigureRow] {
        var rows = [ReportFigureRow(key: "value", title: title, value: Money.format(value, currency: currency))]
        // Its share (the engine's, where it gives one), with what it is a share of under it: "Total assets $153,670.00".
        if basis > 0 && value > 0 {
            let whole = Money.format(basis, currency: currency)
            let part = weight.map { AppLanguage.leftToRight("\(fixed($0 * 100, 1))%") } ?? share(value, basis)
            rows.append(ReportFigureRow(key: "weight", title: String(localized: "Weight"),
                                        value: part, subtitle: "\(label) \(whole)"))
        }
        guard let cost else {
            rows.append(ReportFigureRow(key: "coverage", title: String(localized: "Cost basis isn't available for every account holding this, so gain and return aren't shown."), style: .muted))
            return rows
        }
        rows.append(ReportFigureRow(key: "cost", title: String(localized: "Cost"), value: Money.format(cost, currency: currency)))
        if let gain { rows.append(ReportFigureRow(key: "gain", title: String(localized: "Unrealized Gain"), value: ReportBudget.signed(gain, currency: currency), tone: HoldingsPage.tone(gain))) }
        if let rate { rows.append(ReportFigureRow(key: "rate", title: String(localized: "Return on Cost"), value: rateText(rate), tone: rateTone(rate))) }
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
            let label = assets == nil ? String(localized: "Long Holdings Total") : String(localized: "Total Assets")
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
                                       value: ctx.money(r.dividends), subtitle: r.tax == 0 ? nil : String(localized: "Tax Withheld \(tax)"),
                                       positionAccount: r.account)
            }
            result[h.key] = SecurityDetail(title: title, kind: h.group, instrument: h.instrument,
                                             currency: h.currency, rows: rows, positions: positions, payments: payments,
                                             values: Dictionary(h.positions.map { ($0.account, $0.value) }, uniquingKeysWith: { $0 &+ $1 }),
                                             amounts: h.positions, budgetCurrency: ctx.currency, basis: basis, basisLabel: label, accountIDs: Set(h.accounts),
                                             ofHeld: assets == nil)
        }
        return result
    }

    static func performanceView(_ portfolio: Portfolio, _ ctx: ReportBudget, today: String) -> ReportPerformanceModel {
        let keys = portfolio.months.map(\.month)
        let total = portfolio.total
        let format: (Double) -> String = { ctx.money(rounding: $0) }
        let gainLabel = String(localized: "Gain")
        let putLabel = String(localized: "Net Contributions")
        let returnLabel = String(localized: "Return")
        var yearly: String?
        if let rate = total.yearly {
            let text = rateText(rate)
            yearly = String(localized: "\(text) annualized")
        }
        // What trades realised of the gain, where the accounts' trades are on record.
        var realised: String?
        if let amount = total.realised {
            let text = ctx.signed(amount)
            realised = String(localized: "Realized \(text)")
        }
        let current = portfolio.to >= String(today.prefix(7))
        let valueLabel = current ? String(localized: "Current Value") : String(localized: "Ending Value")
        let valueNote: String? = current
            ? (portfolio.allocation.asOf.isEmpty ? nil : String(localized: "Prices from \(Money.date(portfolio.allocation.asOf))"))
            : (portfolio.to.isEmpty ? nil : String(localized: "end of \(monthName(portfolio.to))"))
        let tiles = [
            ReportTile(label: valueLabel, value: ctx.money(total.end), note: valueNote),
            ReportTile(label: gainLabel, value: ctx.signed(total.gain), note: realised, tone: HoldingsPage.tone(total.gain)),
            ReportTile(label: String(localized: "Total Return"), value: rateText(total.rate), note: yearly, tone: rateTone(total.rate)),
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
        let putIn = portfolio.months.map { Double($0.putIn) as Double? }
        let value = columnModel(label: String(localized: "Value"), keys: keys, series: series, format: format, axis: moneyAxis, unit: ctx.axisUnit,
                                line: ReportLineOverlay(label: putLabel, color: ReportColors.line, values: putIn))
        let valueLegend = series.map { ReportLegendItem(label: $0.label, color: $0.color) } + [ReportLegendItem(label: putLabel, color: ReportColors.line, line: true)]
        let gains = portfolio.months.map { Double($0.gain) }
        var monthly = columnModel(label: String(localized: "Monthly Gain"), keys: keys, series: [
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
                ReportFigureRow(key: "\(id):put", title: String(localized: "Net Contributions"), value: ctx.signed(account.put), style: .child),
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
        let values = portfolio.months.map { Double($0.cumulativeGain) as Double? }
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
        // One way of splitting the holdings, the engine's parts largest first: the first seven have a
        // colour each, and a part can say more under its name. A part's slice is its pieces above
        // zero, and its row says its net.
        let positive = held.positiveTotal ?? held.total
        func ring(_ parts: [PortfolioPart], name: (String) -> String, note: (PortfolioPart) -> String?) -> ReportAllocationRing {
            let most = parts.map(\.share).max() ?? 0
            var slices: [ReportSlice] = []
            var rows: [ReportBarRow] = []
            var others: Int64 = 0
            for (index, part) in parts.enumerated() {
                let color = index <= 6 ? index : ReportColors.other
                let label = name(part.key)
                rows.append(ReportBarRow(key: part.key, label: label, valueText: ctx.money(part.value), detail: part.positive > 0 && positive > 0 ? shareText(part.share) : nil,
                                         color: color, fraction: most > 0 ? max(0, part.share) / most : 0, note: note(part)))
                if positive <= 0 || part.positive <= 0 { continue }
                if color == ReportColors.other {
                    others = others &+ part.positive
                } else {
                    slices.append(ReportSlice(key: part.key, label: label, value: part.positive, valueText: ctx.money(part.positive), color: color))
                }
            }
            if others > 0 {
                slices.append(ReportSlice(key: "__other", label: String(localized: "Other"), value: others, valueText: ctx.money(others), color: ReportColors.other))
            }
            return ReportAllocationRing(amounts: Dictionary(parts.map { ($0.key, $0.value) }, uniquingKeysWith: &+), slices: slices, rows: rows)
        }
        var tiles = [
            ReportTile(label: String(localized: "Holdings"), value: held.count.formatted(.number.locale(.app)), note: ctx.money(held.net ?? held.total)),
            ReportTile(label: String(localized: "Top Holding"), value: positive > 0 ? held.largestShare.map { shareText($0) } ?? "—" : "—", note: portfolio.holdings.first { $0.value > 0 && positive > 0 }?.name),
            ReportTile(label: String(localized: "Top 5 Holdings"), value: positive > 0 ? held.topFiveShare.map { shareText($0) } ?? "—" : "—"),
            ReportTile(label: String(localized: "Cash"), value: positive > 0 ? held.cashShare.map { shareText($0) } ?? "—" : "—", note: ctx.money(held.cash)),
        ]
        let unrealisedLabel = String(localized: "Unrealized Gain")
        let costLabel = String(localized: "Return on Cost")
        if let unrealised = held.unrealised {
            let note = held.unrealisedRate.map { "\(costLabel) \(rateText($0))" }
            tiles.append(ReportTile(label: unrealisedLabel, value: ctx.signed(unrealised), note: note, tone: HoldingsPage.tone(unrealised)))
        }
        let several = portfolio.accounts.count > 1
        let shareLabel = String(localized: "Weight")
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
        if let net = held.net, net != positive {
            let text = ctx.money(positive)
            notes.insert(String(localized: "Long Holdings Total \(text)"), at: 0)
            for component in held.components where component.value < 0 {
                notes.append([accountLabel(ctx, component.account), HoldingsPage.instrumentName(component.instrument),
                              component.currency, ctx.signed(component.value)].joined(separator: " · "))
            }
        }
        var reconciliation: [String] = []
        if let balance = held.balance, held.difference != 0 || held.reconcile.contains(where: { $0.ledger != $0.statement }) {
            let amount = ctx.money(balance)
            let difference = ctx.signed(held.difference)
            let day = held.balanceOn.isEmpty ? "" : " · " + Money.date(held.balanceOn)
            reconciliation.append(String(localized: "Account balance \(amount)") + day + " · " + String(localized: "Difference \(difference)"))
            for row in held.reconcile where row.statement != row.ledger {
                var line = [accountLabel(ctx, row.account), Money.date(row.asOf), fromTo(ctx.money(row.statement), ctx.money(row.ledger))]
                if row.moved != 0 { line.append(String(localized: "Transfer") + " " + ctx.signed(row.moved)) }
                if row.difference != 0 { line.append(String(localized: "Difference") + " " + ctx.signed(row.difference)) }
                reconciliation.append(line.joined(separator: " · "))
            }
        }
        func ofParent(_ part: PortfolioPart) -> String? {
            guard let parent = part.parent, let parentShare = part.parentShare else { return nil }
            let name = HoldingsPage.kindName(parent)
            let weight = shareText(parentShare)
            return String(localized: "reports.shareOfGroup", defaultValue: "\(weight) of \(name)", comment: "An investment type's share of its parent group, for example 80% of Funds.")
        }
        // Each ring's keys are the ones a pick filters the holdings by (`allocationKey`), so a slice lists its own;
        // every ring in the engine's order (the part above zero, then the net, then the name).
        return ReportAllocationModel(securities: securityDetails(portfolio, ctx),
                                     byType: held.byInstrument.isEmpty ? nil : ring(held.byInstrument, name: HoldingsPage.instrumentName, note: ofParent),
                                     reconciliation: reconciliation, currency: ctx.currency, tiles: tiles, total: ctx.money(held.net ?? held.total), asOf: asOf,
                                     byKind: ring(held.kinds, name: { $0 == otherInvestmentsKey ? SheetSection.otherInvestments : HoldingsPage.kindName($0) },
                                                  note: { _ in nil }),
                                     byAccount: ring(held.byAccount, name: { accountLabel(ctx, $0) }, note: { _ in nil }),
                                     // A currency's own amount, where it isn't the budget's.
                                     byCurrency: ring(held.byCurrency, name: { AppLanguage.leftToRight($0) },
                                                      note: { HoldingsPage.ownAmount($0.amount, code: $0.key, budget: ctx.currency) }),
                                     holdings: rows, notes: notes)
    }

    /// What the accounts earned and were charged over the range: by month, then line by line.
    static func investmentIncomeView(_ portfolio: Portfolio, _ ctx: ReportBudget) -> ReportInvestmentIncomeModel {
        let paid = portfolio.income
        // Commissions on trades are known by the month for accounts with their trades on record, and
        // as one figure a statement for the rest: that figure's dates are the statement's, so it is
        // shown beside the totals, not in them.
        let commissionsLabel = String(localized: "Trade Commissions")
        let (earned, costs, net) = (paid.earned, paid.costs, paid.net)
        let dividends = String(localized: "Dividends")
        let interest = String(localized: "Interest")
        let tax = String(localized: "Tax Withheld")
        let fees = String(localized: "Account Fees")
        let other = String(localized: "Other")
        let netLabel = String(localized: "Net")
        let yieldText = paid.yieldRate.map { HoldingsPage.figure(HoldingsPage.tenths($0)) } ?? "—"
        let earnedLabel = String(localized: "Dividends & Interest")
        let costsLabel = String(localized: "Fees, Tax & Commissions")
        let tiles = [
            ReportTile(label: earnedLabel, value: ctx.signed(earned), tone: HoldingsPage.tone(earned)),
            ReportTile(label: costsLabel, value: ctx.signed(costs), tone: costs < 0 ? .negative : .none),
            ReportTile(label: netLabel, value: ctx.signed(net), tone: HoldingsPage.tone(net)),
            ReportTile(label: String(localized: "Income Yield"), value: yieldText, note: String(localized: "Period income over average value (not annualized)")),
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
        let chart = series.isEmpty ? nil : columnModel(label: String(localized: "Income & Fees"), keys: keys, series: series,
                                                       format: { ctx.signed(jround($0)) }, axis: moneyAxis, unit: ctx.axisUnit)
        let months = paid.months.map { m -> ReportFigureRow in
            let figures: [(label: String, amount: Int64)] = [(dividends, m.dividends), (interest, m.interest), (tax, m.tax), (fees, m.fees),
                                                             (commissionsLabel, m.commissions ?? 0), (other, m.other)]
            let parts = figures.filter { $0.amount != 0 }.map { "\($0.label) \(ctx.signed($0.amount))" }
            return ReportFigureRow(key: m.month, title: monthName(m.month, short: true), value: ctx.signed(m.net),
                                   subtitle: parts.isEmpty ? nil : parts.joined(separator: " · "), tone: m.net < 0 ? .negative : .none)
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
        if let monthly = paid.commissionsByMonth, monthly != 0 {
            rows.append(ReportFigureRow(key: "commissions", title: commissionsLabel, value: ctx.signed(monthly), tone: monthly < 0 ? .negative : .none))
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
        // fees and trade commissions it was charged; the rows add up to the tiles.
        var accounts: [ReportFigureRow] = []
        if paid.byAccount.count > 1 {
            for account in paid.byAccount {
                let id = account.accountId
                let earnedText = ctx.signed(account.earned)
                let costsText = ctx.signed(account.costs)
                accounts.append(ReportFigureRow(key: "account:\(id)", title: accountLabel(ctx, id), value: ctx.signed(account.net),
                                                subtitle: "\(earnedLabel) \(earnedText) · \(costsLabel) \(costsText)", tone: account.net < 0 ? .negative : .none))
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
            rows.append(ReportFigureRow(key: "untied:" + a.accountId, title: String(localized: "Unattributed Dividends"), value: ctx.money(a.untied ?? 0), subtitle: accountLabel(ctx,a.accountId)))
        }
        var dated = [String: [ReportFigureRow]]()
        for (i, month) in keys.enumerated() {
            dated[month] = lines.compactMap { line in
                let amount = line.values[i]
                return amount == 0 ? nil : ReportFigureRow(key: line.key, title: line.label, value: ctx.signed(amount), tone: HoldingsPage.tone(amount))
            }
        }
        return ReportInvestmentIncomeModel(monthRows: dated, securities: securityDetails(portfolio, ctx), tiles: tiles,
                                           reporting: !paid.reporting.isEmpty || !paid.commissions.isEmpty || paid.commissionsByMonth != nil, chart: chart,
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
        guard !portfolio.accounts.isEmpty || portfolio.depositGain != nil, !portfolio.months.isEmpty else { return nil }
        let keys = portfolio.months.map(\.month)
        let partial = partialIndex(keys, current: current)
        let values = portfolio.months.map { $0.value + (portfolio.depositValues[$0.month] ?? 0) }
        let closing = portfolio.total.end + (portfolio.depositValues[portfolio.to] ?? 0)
        let gain = ctx.signed(portfolio.total.gain)
        let gainText = portfolio.total.rate.map { "\(gain) · \(rateText($0))" } ?? gain
        let gainLabel = String(localized: "Gain")
        let titles = keys.enumerated().map { $0.offset == partial ? soFar(monthName($0.element)) : monthName($0.element) }
        let series = ReportMiniSeries(label: String(localized: "Value"), color: 0, values: values, texts: values.map { ctx.money($0) })
        let note = portfolio.depositGain.map { String(localized: "Term deposits") + " · " + gainLabel + " " + ctx.signed($0) } ?? "\(gainLabel) \(gainText)"
        return ReportOverviewCard(id: "investments", figure: ctx.money(closing), negative: closing < 0,
                                  note: note, noteTone: HoldingsPage.tone(portfolio.depositGain ?? portfolio.total.gain),
                                  bars: ReportMiniBarsModel(labels: keys.map { monthAbbrev($0) }, series: [series], titles: titles,
                                                            short: [values.map { compactMoney(Double($0)) }], partial: partial))
    }

    /// Builds a report's body. Forecast has its own data and builder, the Investments reports
    /// theirs (`investmentsView`) and the balance sheet its own (`balanceSheetView`); Net worth takes
    /// the investments report when the budget has holdings.
    static func reportView(_ id: String, _ data: ReportData, _ ctx: ReportBudget, _ scope: ReportScope, _ options: ReportOptions,
                           portfolio: Portfolio? = nil) -> ReportBody? {
        guard !data.months.isEmpty else { return nil }
        switch id {
        case "categories":
            if let category = options.category {
                return .categories(subcategoryView(data, ctx, category: category, group: options.group, today: scope.today))
            }
            return .categories(options.flat && options.group == nil ? flatCategoryView(data, ctx, today: scope.today)
                               : categoryView(data, ctx, group: options.group, today: scope.today))
        case "payees": return .payees(payeeView(data, ctx))
        case "trends": return .trends(overTimeView(data, ctx, byGroup: options.byGroup))
        case "calendar": return .calendar(calendarView(data, ctx, scope))
        case "incomeExpense": return .incomeExpense(incomeExpenseView(data, ctx, someCategories: scope.someCategories))
        case "income": return .income(incomeView(data, ctx))
        case "cashflow": return .cashflow(cashFlowView(data, ctx, someCategories: scope.someCategories))
        case "networth": return .networth(netWorthView(data, ctx, accounts: scope.accounts, portfolio: portfolio))
        case "balances": return .balances(balancesView(data, ctx, accounts: scope.accounts, picked: options.chartAccounts))
        case "age": return .age(ageView(data))
        default: return nil
        }
    }

    // MARK: Overview

    /// The income card's sentence, from how the engine compares income with spending.
    static func incomeLead(_ lead: ReportIncomeLead) -> String {
        switch lead {
        case .nothing: String(localized: "Nothing earned or spent in these months.")
        case .about: String(localized: "On average, you're spending about what you make.")
        case .spendingMore: String(localized: "On average, you're spending more than you make.")
        case .spendingLess: String(localized: "On average, you're spending less than you make.")
        }
    }

    /// How far ahead the overview's Forecast card looks, in months.
    static let overviewMonthsAhead = 6

    /// The overview's Forecast card: the lowest balance the budget accounts reach in the months
    /// ahead and when, over the forecast's line, with the everyday spending the report suggests.
    static func forecastCard(_ data: ReportForecastData, _ ctx: ReportBudget, today: String) -> ReportOverviewCard {
        let lowest = data.lowest.balance
        let when = data.lowest.date == today ? String(localized: "today") : Money.date(data.lowest.date)
        let chart = forecastView(data, ctx, accounts: [], months: overviewMonthsAhead, start: today).chart
        return ReportOverviewCard(id: "forecast", figure: ctx.money(lowest), negative: lowest < 0,
                                  note: String(localized: "Lowest Projected Balance") + " · " + when,
                                  line: chart.without([String(localized: "Only what's scheduled")]))
    }

    /// The Reports overview: a card for each report over the months given (six, on the Reports
    /// tab). Investments has its card when the investments report is given and has accounts,
    /// Savings & Deposits when its card is, and Forecast when the forecast is given.
    static func overviewModel(_ data: ReportData, _ ctx: ReportBudget, current: String? = Dates.currentMonth, portfolio: Portfolio? = nil,
                              savings: ReportOverviewCard? = nil, forecast: ReportForecastData? = nil, today: String = Dates.today) -> ReportOverviewModel? {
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
        let average = ctx.money(data.figures.spendingPerMonth)
        cards.append(ReportOverviewCard(
            id: "spending", figure: ctx.money(last.spending), note: String(localized: "avg \(average) a month"),
            bars: ReportMiniBarsModel(labels: labels, series: [mini(String(localized: "Spending"), 0, spent, ctx.money)], titles: titles,
                                      short: [short(spent)], partial: partial)))

        // Income: what was earned less what was spent over the months, over the two side by side.
        let kept = data.figures.netIncome
        cards.append(ReportOverviewCard(
            id: "income", figure: ctx.signed(kept), negative: kept < 0, note: incomeLead(data.figures.incomeLead),
            bars: ReportMiniBarsModel(labels: labels, series: [
                mini(String(localized: "Income"), 0, data.months.map(\.income), ctx.money),
                mini(String(localized: "Spending"), 1, spent, ctx.money),
            ], titles: titles, partial: partial)))

        // Net worth: what it is now, with its change over the months, over net worth by month.
        let worth = data.months.map(\.netWorth)
        let change = data.figures.netWorthChange
        let changeText = ctx.signed(change)
        cards.append(ReportOverviewCard(
            id: "networth", figure: ctx.money(last.netWorth), negative: last.netWorth < 0, note: String(localized: "\(changeText) in this period"),
            noteTone: change > 0 ? .positive : change < 0 ? .negative : .none,
            bars: ReportMiniBarsModel(labels: labels, series: [mini(String(localized: "Net Worth"), 0, worth, ctx.money)], titles: titles,
                                      short: [short(worth)], partial: partial)))

        // Balance sheet: what is owned, with what is owed, as one bar split between them.
        let owed = ctx.money(last.debt)
        let ownedLabel = String(localized: "Total Assets")
        let owedLabel = String(localized: "Total Debts")
        var parts: [ReportSpendRow] = []
        if last.assets > 0 {
            parts.append(ReportSpendRow(key: "assets", label: String(localized: "Assets"), valueText: ctx.money(last.assets), color: 0, weight: last.assets))
        }
        if last.debt > 0 {
            parts.append(ReportSpendRow(key: "debts", label: String(localized: "Debts"), valueText: owed, color: 1, weight: last.debt))
        }
        cards.append(ReportOverviewCard(id: "balance", figure: ctx.money(last.assets), negative: last.assets < 0, note: "\(ownedLabel) · \(owedLabel) \(owed)",
                                        parts: parts.isEmpty ? nil : parts))

        if let portfolio, let held = investmentsCard(portfolio, ctx, current: current) { cards.append(held) }
        if let savings { cards.append(savings) }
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
        let events = json.rows("events").map { e in
            ReportForecastEvent(date: e.text("date"), amount: e.long("amount"), payee: e.text("payee"), accountId: e.text("accountId"),
                                peerId: optional(e, "peerId"), categoryId: optional(e, "categoryId"), scheduleId: optional(e, "scheduleId"),
                                invested: e["invested"] == .bool(true), spending: e.long("spending"),
                                needsCategory: e["needsCategory"] == .bool(true), dueDate: optional(e, "dueDate"), count: max(1, Int(e.long("count"))),
                                expected: e["expected"] == .bool(true))
        }
        func point(_ p: JSON) -> ReportForecastPoint { ReportForecastPoint(date: p.text("date"), balance: p.long("balance")) }
        // Each line names its event or planned bill by its place in those lists.
        let comingUp = json.rows("comingUp").map { c in
            let event = c["event"].isNull ? nil : Int(c.long("event"))
            let planned = c["planned"].isNull ? nil : Int(c.long("planned"))
            return ReportForecastItem(date: c.text("date"), amount: c.long("amount"),
                                      event: event.flatMap { events.indices.contains($0) ? events[$0] : nil },
                                      planned: planned.flatMap { ahead.planned.indices.contains($0) ? ahead.planned[$0] : nil },
                                      balance: c.long("balance"))
        }
        return ReportForecastData(
            balances: ReportAmounts(json: json["balances"]),
            events: events,
            recentSpending: json.long("recentSpending"),
            ahead: ahead,
            dueNow: json.rows("dueNow").map { d in
                ReportForecastDue(kind: d.text("kind"), scheduleId: optional(d, "scheduleId"), loanAccountId: optional(d, "loanAccountId"),
                                  payee: d.text("payee"), accountId: d.text("accountId"), categoryId: optional(d, "categoryId"), amount: d.long("amount"),
                                  dueDate: d.text("dueDate"), latest: d.text("latest"), count: max(1, Int(d.long("count"))), date: optional(d, "date"))
            },
            incomplete: json["incomplete"] == .bool(true),
            closedPayouts: json.rows("closedPayouts").map { ReportClosedPayout(accountId: $0.text("accountId"), name: $0.text("name"), destination: $0.text("destination")) },
            accountCount: Int(json.long("accountCount")),
            opening: json.long("opening"), knownIn: json.long("knownIn"), knownOut: json.long("knownOut"),
            known: json["known"].array.map(\.int), line: json["line"].array.map(\.int), lowest: point(json["lowest"]), end: json.long("end"),
            monthEnds: json.rows("monthEnds").map(point), comingUp: comingUp,
            pastDays: json.rows("pastDays").map { ReportPastDay(date: $0.text("date"), moneyIn: $0.long("moneyIn"), moneyOut: $0.long("moneyOut")) })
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

    /// The forecast as the engine worked it out for `accounts` (the ones asked for) from `start`, today.
    static func forecastView(_ data: ReportForecastData, _ ctx: ReportBudget, accounts: Set<String>, months: Int, start: String) -> ReportForecastModel {
        let a = data.ahead
        let monthly = a.everyday
        // The engine's line runs a day at a time from today; the chart names each day.
        let days = Array(ReportMath.days(from: start, through: addMonths(day: start, months), limit: 2000).prefix(data.line.count))
        let line = data.line.prefix(days.count)
        let knownLine = data.known.prefix(days.count)
        let lowest = data.lowest.balance
        let end = data.end
        let accountCount = data.accountCount
        var categoryName: [String: String] = [:]
        for category in ctx.categories { categoryName[category.id] = category.name }
        let forecast = String(localized: "Forecast")
        let knownOnly = String(localized: "Only what's scheduled")
        let today = String(localized: "Today")
        let chart = linesModel(label: String(localized: "Forecast balance of budget accounts for the next \(months) months", locale: .app), keys: days, series: [
            ReportLineSeries(key: "forecast", label: forecast, color: 0, values: line.map { Double($0) }),
            ReportLineSeries(key: "known", label: knownOnly, color: 1, values: knownLine.map { Double($0) }, dashed: true),
        ], format: { ctx.money(rounding: $0) }, axis: { compactMoney($0) }, unit: ctx.axisUnit,
           xTick: { day, index in index == 0 ? plainTick(today) : day.hasSuffix("-01") ? plainTick(monthAbbrev(day)) : nil },
           title: { Money.date($0) })
        let noPayee = String(localized: "No payee")
        let entered = " · " + String(localized: "entered"), expected = " · " + String(localized: "expected")
        let rows = data.comingUp.enumerated().map { i, item -> ReportForecastRow in
            let title: String
            let other: String
            if let e = item.event {
                let peer = ctx.accountName(e.peerId)
                let unnamed = ctx.transferTitle(schedule: e.scheduleId, peer: e.peerId, from: e.accountId, amount: e.amount) ?? noPayee
                title = (e.payee.isEmpty ? unnamed : e.payee) + (e.expected ? expected : e.scheduleId == nil ? entered : "")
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
                                     amount: ctx.money(item.amount), amountPositive: item.amount >= 0, balance: ctx.money(item.balance),
                                     balanceNegative: item.balance < 0,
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
            return ReportForecastDueRow(key: "\(d.kind):\(d.scheduleId ?? d.loanAccountId ?? ""):\(d.accountId):\(d.dueDate)", title: named.isEmpty ? noPayee : named,
                                        due: dueLabel(d.dueDate, d.count), amount: ctx.money(d.amount), amountPositive: d.amount >= 0, counted: counted)
        }
        let fromToday = ctx.signed(end &- data.opening)
        let scheduledOrEntered = String(localized: "scheduled or entered")
        return ReportForecastModel(tiles: [
            ReportTile(label: today, value: ctx.money(data.opening), note: String(localized: "in \(accountCount) budget accounts", locale: .app)),
            ReportTile(label: String(localized: "Lowest Balance"), value: ctx.money(lowest),
                       note: data.lowest.date == start ? String(localized: "today") : Money.date(data.lowest.date), tone: lowest < 0 ? .negative : .none),
            ReportTile(label: String(localized: "In \(months) months", locale: .app), value: ctx.money(end), note: String(localized: "\(fromToday) from today"),
                       tone: end < 0 ? .negative : .none),
            ReportTile(label: String(localized: "Known Cash In"), value: ctx.money(data.knownIn), note: scheduledOrEntered),
            ReportTile(label: String(localized: "Known Cash Out"), value: ctx.money(data.knownOut), note: scheduledOrEntered),
        ], chart: chart, legend: [ReportLegendItem(label: forecast, color: 0, line: true),
                                  ReportLegendItem(label: knownOnly, color: 1, line: true, dashed: true)],
           everyday: monthly, everydayText: ctx.money(monthly),
           suggestion: a.everydayTyped && monthly != a.suggested ? String(localized: "Use the suggested \(ctx.money(a.suggested))") : nil,
           help: everydayHelp(a, ctx),
           count: String(localized: "\(data.comingUp.count) transactions", locale: .app), rows: rows,
           income: a.incomeMonthly, incomeText: ctx.money(a.incomeMonthly), incomeHelp: incomeHelp(a), payday: a.payday, wholeBudget: a.wholeBudget,
           footnote: a.planned.isEmpty ? String(localized: "Balances here count known transactions only.")
               : String(localized: "Balances here count known transactions, and bills and income from your plan; not everyday spending."),
           expected: a.incomeSource == "expected" ? a.incomeMonthly : nil, dueNow: dueNow, missing: forecastMissing(data))
    }

    /// What the forecast leaves out, a sentence each.
    static func forecastMissing(_ data: ReportForecastData) -> [String] {
        (data.incomplete ? [String(localized: "A planned loan couldn't be projected, so its payments are missing here.")] : [])
            + data.closedPayouts.map { String(localized: "\($0.name) pays into \($0.destination), which is closed, so its money is missing here.") }
    }

    /// "due 2026-12-17", or "3 due since 2026-10-10" for several.
    static func dueLabel(_ date: String, _ count: Int) -> String {
        count > 1 ? String(localized: "\(count) due since \(Money.date(date))", locale: .app) : String(localized: "due \(Money.date(date))")
    }

    // MARK: The transactions behind a figure

    private static func drillRange(_ from: String, _ to: String, _ accounts: Set<String>) -> String {
        (from == to ? Money.date(from) : "\(Money.date(from)) – \(Money.date(to))") + (accounts.isEmpty ? "" : " · " + String(localized: "chosen accounts"))
    }

    /// The engine's drill (`reportDrill`): its lines, newest first, with its total, transaction count
    /// and average. Spending is positive there, so lines show it as the register does (negative);
    /// in the `income` dimension money received is positive, as the lines show it. A line with a
    /// subcategory (the lines' `subcategoryId`) shows its path, "Food › Coffee".
    static func drill(_ json: JSON, _ budget: JSON, _ ctx: ReportBudget, income: Bool, from: String, to: String, accounts: Set<String>) -> ReportDrillModel {
        let items = json["items"].array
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
                                    amount: income ? part.long("amount") : -part.long("amount"), subcategoryId: child?.id)
        }
        return ReportDrillModel(
            range: drillRange(from, to, accounts), figureLabel: income ? String(localized: "Received") : String(localized: "Spent"),
            figure: ctx.money(json.long("total")), count: "\(json.long("transactionCount"))",
            average: json["average"].isNull ? "—" : ctx.money(json.long("average")),
            lines: entries.map { e in
                ReportDrillLine(key: "\(e.transaction.text("id")):\(e.index)", transactionId: e.transaction.text("id"), payee: e.payee,
                                detail: [Money.date(e.date), e.account, e.category].filter { !$0.isEmpty }.joined(separator: " · "),
                                amount: ctx.money(e.amount), positive: e.amount > 0, subcategoryId: e.subcategoryId)
            },
            records: records)
    }

    /// The drill's request: the report's scope, and a category's choice of lines as the engine's selector.
    static func drillRequest(_ params: JSON, choice: SubcategoryChoice) -> JSON {
        var request = params
        if let selector = choice.selector { request["subcategory"] = selector }
        return request
    }

    /// A row's name as every read of the engine's rows says it: the child's, numbered when another
    /// has the same one, or No subcategory.
    static func subcategoryName(_ row: JSON) -> String {
        guard !row["subcategoryId"].isNull, !row.text("subcategoryId").isEmpty else { return String(localized: "No subcategory") }
        let ordinal = row.long("ordinal")
        return ordinal > 1 ? "\(row.text("name")) (\(ordinal))" : row.text("name")
    }

    /// The rows of a `subcategoryBreakdown` answer, as the engine orders them (plain last); a shared name is numbered.
    static func subcategoryRows(_ json: JSON, _ ctx: ReportBudget) -> ReportSubcategoryRows {
        ReportSubcategoryRows(total: ctx.money(json.long("total")), rows: json["rows"].array.map { row in
            ReportSubcategoryRow(subcategoryId: row["subcategoryId"].isNull ? nil : row.text("subcategoryId"), name: subcategoryName(row),
                                 archived: row.flag("archived"), amount: ctx.money(row.long("amount")))
        })
    }

    /// The engine's `subcategoryActivity` for a budget month: every category with subcategories, by
    /// its id, its Activity beside its Spending, over every account.
    static func activitySpending(_ json: JSON) -> [String: ActivitySpending] {
        json["categories"].object.mapValues { category in
            ActivitySpending(total: category.long("total"), rows: category["rows"].array.map { row in
                let id = row["subcategoryId"].isNull ? "" : row.text("subcategoryId")
                return ActivitySpending.Row(choice: id.isEmpty ? .plain : .child(id), name: subcategoryName(row), archived: row.flag("archived"),
                                            amount: row.long("amount"))
            }, excluded: category.long("excluded"), own: category.long("own"))
        }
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
}
