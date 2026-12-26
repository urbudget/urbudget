import SwiftUI
import Observation
import UniformTypeIdentifiers

/// A view of a report: one of the report bodies, by the id it has always had, with its label on
/// the report's switch, the report it is a view of, what it shows, and whether the Categories
/// filter applies.
struct ReportInfo: Identifiable, Hashable {
    var id: String
    var label: String
    /// The report it is a view of: a `ReportTopic` id.
    var report: String
    var blurb: String
    var categories = false

    /// Every view, each report's in the order of its switch: a report opens on its first.
    static let all: [ReportInfo] = [
        ReportInfo(id: "categories", label: String(localized: "Categories"), report: "spending",
                   blurb: String(localized: "Where your money went, by group and category, and how last month compares."), categories: true),
        ReportInfo(id: "payees", label: String(localized: "Payees"), report: "spending",
                   blurb: String(localized: "Who you pay most, and how often."), categories: true),
        ReportInfo(id: "trends", label: String(localized: "Over Time"), report: "spending",
                   blurb: String(localized: "Spending month by month, by group or in total."), categories: true),
        ReportInfo(id: "calendar", label: String(localized: "Calendar"), report: "spending",
                   blurb: String(localized: "Spending day by day: busy days, quiet days and weekdays."), categories: true),
        ReportInfo(id: "incomeExpense", label: String(localized: "Income vs. Spending"), report: "income",
                   blurb: String(localized: "Income, spending and the surplus left in your budget."), categories: true),
        ReportInfo(id: "income", label: String(localized: "Sources"), report: "income",
                   blurb: String(localized: "Where your income comes from, and how steady it is.")),
        ReportInfo(id: "cashflow", label: String(localized: "Cash Flow"), report: "income",
                   blurb: String(localized: "Account movements across your budget boundary, including credit purchases."), categories: true),
        ReportInfo(id: "networth", label: String(localized: "Over Time"), report: "networth",
                   blurb: String(localized: "What you own minus what you owe, month by month.")),
        ReportInfo(id: "balances", label: String(localized: "By Account"), report: "networth",
                   blurb: String(localized: "Each account's balance at the end of every month.")),
        ReportInfo(id: "balance", label: String(localized: "Balance Sheet"), report: "balance",
                   blurb: String(localized: "Assets and debts by type, with the ratios that matter.")),
        ReportInfo(id: "performance", label: String(localized: "Performance"), report: ReportTopic.investments,
                   blurb: String(localized: "How your investments did: their value, what you put in, and what they gained.")),
        ReportInfo(id: "allocation", label: String(localized: "Allocation"), report: ReportTopic.investments,
                   blurb: String(localized: "What your investments are in today, across all your accounts.")),
        ReportInfo(id: "investmentIncome", label: String(localized: "Income & Fees"), report: ReportTopic.investments,
                   blurb: String(localized: "Dividends and interest earned, and the tax and fees paid.")),
        ReportInfo(id: ReportTopic.savings, label: String(localized: "Balances"), report: ReportTopic.savings,
                   blurb: String(localized: "Available balances, term deposits and earnings.")),
        ReportInfo(id: ReportTopic.liquidity, label: String(localized: "Liquidity"), report: ReportTopic.savings,
                   blurb: String(localized: "What your whole budget can spend today, and what's locked in certificates.")),
        ReportInfo(id: "forecast", label: String(localized: "Projected Balances"), report: "forecast",
                   blurb: String(localized: "Where your cash and card balances are heading, from what's scheduled.")),
        ReportInfo(id: "age", label: String(localized: "Cash Age"), report: "forecast",
                   blurb: String(localized: "How long money waits in your accounts before you spend it.")),
    ]

    static func find(_ id: String) -> ReportInfo { all.first { $0.id == id } ?? all[0] }

    /// Whether any account of the budget has holdings: the Investments report is about them.
    static func hasHoldings(_ budget: JSON?) -> Bool {
        !(budget?.rows(Investments.key).isEmpty ?? true) || budget?.rows("accounts").contains { $0.text("accountType") == "termDeposit" } == true
    }
}

/// One of the reports: its name, the question it answers, its symbol, and the views inside it.
/// Investments is listed only once an account has holdings, and Savings & Deposits once there is
/// a savings account or one for certificates.
struct ReportTopic: Identifiable, Hashable {
    var id: String
    var label: String
    var question: String
    var icon: String

    static let investments = "investments"
    static let savings = "savingsDeposits"
    /// Savings & Deposits' second view, for a budget certificates back.
    static let liquidity = "liquidity"
    static let all: [ReportTopic] = [
        ReportTopic(id: "spending", label: String(localized: "Spending"), question: String(localized: "Where did my money go?"), icon: "chart.pie"),
        ReportTopic(id: "income", label: String(localized: "Income"), question: String(localized: "Am I spending less than I earn?"),
                    icon: "arrow.left.arrow.right"),
        ReportTopic(id: "networth", label: String(localized: "Net Worth"), question: String(localized: "What am I worth, and why did it change?"),
                    icon: "chart.line.uptrend.xyaxis"),
        ReportTopic(id: "balance", label: String(localized: "Balance Sheet"), question: String(localized: "What do I own and owe?"),
                    icon: "building.columns"),
        ReportTopic(id: investments, label: String(localized: "Investments"), question: String(localized: "How are my investments doing?"), icon: "percent"),
        ReportTopic(id: savings, label: String(localized: "Savings & Deposits"), question: String(localized: "How are my savings doing?"), icon: "banknote"),
        ReportTopic(id: "forecast", label: String(localized: "Forecast"), question: String(localized: "What's coming up?"),
                    icon: "chart.line.flattrend.xyaxis"),
    ]

    static func find(_ id: String) -> ReportTopic { all.first { $0.id == id } ?? all[0] }

    /// The reports to list: Investments only when there are holdings, Savings & Deposits only
    /// when an account is for either.
    static func shown(holdings: Bool, savings: Bool = false) -> [ReportTopic] {
        all.filter { $0.id == investments ? holdings : $0.id == Self.savings ? savings : true }
    }

    static func shown(_ budget: JSON?) -> [ReportTopic] {
        shown(holdings: ReportInfo.hasHoldings(budget), savings: SavingsReportModel.has(budget))
    }

    /// Its views, in the order of its switch.
    var views: [ReportInfo] { ReportInfo.all.filter { $0.report == id } }

    /// Spending and Income leave out money moved into or out of investment accounts, and say so under their filter chip.
    var leavesOutInvested: Bool { id == "spending" || id == "income" }

    /// The view a report opens on: the one last used in it this session, else its first.
    static func view(of report: String, remembered: [String: String] = [:]) -> String {
        let views = find(report).views
        if let last = remembered[report], views.contains(where: { $0.id == last }) { return last }
        return views.first?.id ?? ReportInfo.all[0].id
    }

    /// Where an id leads. There were once fifteen reports, each called by what is now a view's
    /// id: such an id is still that view, in its report. A report's own id is the view it opens on.
    static func resolve(_ id: String, remembered: [String: String] = [:]) -> String {
        if ReportInfo.all.contains(where: { $0.id == id }) { return id }
        return view(of: id, remembered: remembered)
    }
}

/// Where the reports' navigation goes: a report at one of its views, by the view's id (or one
/// group, or one category, of Spending by category), the transactions behind a figure, an account's own page,
/// one month's balance sheet, the performance behind a figure, or one holding. Every page a
/// report opens is a value on the path, so Back always returns through each page in turn.
enum ReportNav: Hashable {
    case report(String, group: String?, category: String? = nil)
    case drill(ReportDrillRequest)
    case holdings(String)
    case statement(ReportStatementRequest)
    case performance(ReportPerformanceLink)
    case security(ReportSecurityLink)
}

/// One month's balance sheet, for the accounts the report it came from was filtered to. The page
/// works out its own request when it loads, from the budget as it then stands.
struct ReportStatementRequest: Hashable {
    var month: String
    var accounts: [String]
}

/// Performance for exactly the months and tracked accounts a figure counted, opened from that
/// figure: it leaves the reports' shared period and filters untouched.
struct ReportPerformanceLink: Hashable {
    var scope: ReportPerformanceScope
    var pin: String?
    /// Where it was opened from ("Net worth"), said over its figures.
    var origin: String
}

/// One holding's page; with `accounts`, only its positions in those accounts.
struct ReportSecurityLink: Hashable {
    var detail: SecurityDetail
    var accounts: Set<String>? = nil
}

extension ReportMath {
    /// The accounts the wealth reports ask the investments report for: those counted in net worth
    /// among the ones chosen (all, when none are). None at all is `[""]`, never the API's "all".
    static func wealthAccounts(_ budget: JSON?, chosen: Set<String>) -> [String] {
        let ids = (budget?.rows("accounts") ?? []).filter {
            $0.flag("netWorth", true) && (chosen.isEmpty || chosen.contains($0.text("id")))
        }.map { $0.text("id") }
        return ids.isEmpty ? [""] : ids.sorted()
    }
}

/// A page a report opens that isn't a report: the same wherever the reports' stack is.
private struct ReportNavPage: View {
    var nav: ReportNav
    var cache: ReportBudgetCache

    var body: some View {
        switch nav {
        case .report, .drill: EmptyView()
        case .holdings(let account): ReportHoldingsPage(accountId: account)
        case .statement(let request): MonthlyStatement(request: request, cache: cache)
        case .performance(let link): LinkedPerformance(link: link, cache: cache)
        case .security(let link): SecurityPage(detail: link.detail, accounts: link.accounts)
        }
    }
}

/// An account's own page, opened from a report: what it holds, or its certificates or interest.
private struct ReportHoldingsPage: View {
    @Environment(BudgetStore.self) private var store
    var accountId: String

    var body: some View {
        if let account = store.budget?.row("accounts", id: accountId) {
            if account.keepsDeposits {
                if store.supportsDeposits { DepositPageView(account: account) }
            } else { HoldingsPageView(account: account) }
        } else {
            Color.groupedBackground.ignoresSafeArea()
        }
    }
}

/// The transactions behind a report figure, in the range and filters of the report it came from.
struct ReportDrillRequest: Hashable {
    var from: String
    var to: String
    var accounts: [String]
    var categories: [String]
    var target: ReportDrillTarget

    var params: JSON {
        ["from": .string(from), "to": .string(to), "accountIds": JSON(accounts), "categoryIds": JSON(categories),
         "dimension": .string(target.dimension), "key": .string(target.key)]
    }
}

/// The range and filters every report shares, as Android keeps them across its reports.
@Observable
final class ReportFilters {
    /// Nil until someone picks a range: the last twelve months ending with the budget's month.
    var range: ReportRange?
    var accounts: Set<String> = []
    var categories: Set<String> = []
    /// The view last used in each report this session, by the report's id.
    var views: [String: String] = [:]
}

/// Reads a budget for reports once per snapshot, from whichever task asks first.
final class ReportBudgetCache: @unchecked Sendable {
    private let lock = NSLock()
    private var last: (version: Int, value: ReportBudget)?

    /// The budget as read for this snapshot, if it has been: what can be had without reading it now.
    func peek(version: Int) -> ReportBudget? {
        lock.withLock { last?.version == version ? last?.value : nil }
    }

    func get(version: Int, budget: JSON?) -> ReportBudget {
        if let hit = lock.withLock({ last }), hit.version == version { return hit.value }
        let value = ReportMath.parseBudget(budget ?? [:], today: Dates.today)
        lock.withLock { last = (version, value) }
        return value
    }
}

/// Reports: an overview with a card for each report (Spending, Income, Net worth, Balance sheet,
/// Investments once an account has holdings, Savings & Deposits once one is for either, Forecast),
/// each with its question, a figure and a small chart over six months. A card opens its report, which has a switch between its
/// views, one filter chip, charts and tables worked out by the shared engine, and opens the
/// transactions behind a figure.
struct ReportsView: View {
    @Environment(BudgetStore.self) private var store
    @State private var path: [ReportNav] = []
    @State private var filters = ReportFilters()
    @State private var cache = ReportBudgetCache()
    @State private var span = WindowSpan()
    @Environment(\.fold) private var fold
    @Environment(\.searchHost) private var search

    init() {}

    /// On a wide window the list of the reports stays at the side and the Overview, or the
    /// report chosen, is beside it; Back from a report returns to the Overview.
    var body: some View {
        // By the window's width, or by a fold: the list ends where it runs and the report takes the far side.
        let split = WideLayout.split(.reports, span: span, fold: fold)
        let wide = split != nil
        HStack(spacing: 0) {
            if let split {
                NavigationStack {
                    ReportsIndex(open: shown) { id in
                        path = id.map { [.report(ReportTopic.view(of: $0, remembered: filters.views), group: nil)] } ?? []
                    }
                        .startPaneContent()
                        .barTitle(Text("Reports"))
                }
                .environment(\.startPane, true)
                // On the start side of a fold the list keeps clear of the dock the tabs stand in.
                .contentMargins(.bottom, split.hinge && fold.docksTabs ? FoldDock.room : 0, for: .scrollContent)
                .frame(width: split.list)
                if split.hinge { FoldGap(width: split.gap) } else { Divider().ignoresSafeArea() }
            }
            NavigationStack(path: $path) {
                ReportsOverview(cache: cache, filters: filters)
                    .barTitle(wide ? Text("Overview") : Text("Reports"))
                    .toolbar {
                        ToolbarItem(placement: .trailingBar) { GuidePageHelpButton(page: "reports") }
                        ToolbarItem(placement: .trailingBar) { AssistantBarButton(page: "reports") }
                        ToolbarItem(placement: .trailingBar) { BudgetActionsMenu() }
                    }
                    .searchResults(.reports)
                    // The page's tour starts on the Overview, where its stops are.
                    .startsGuideTour("reports") { path = [] }
                    .navigationDestination(for: ReportNav.self) { nav in
                        switch nav {
                        case .report(let id, let group, let category):
                            // Beside the list, another report takes this one's place, so the list's mark follows.
                            ReportPage(id: id, group: group, category: category, filters: filters, cache: cache,
                                       switchTo: wide && group == nil && category == nil ? { path = [.report($0, group: nil)] } : nil) { path.append($0) }
                                .id(nav)
                                .searchResults()
                        case .drill(let request):
                            ReportDrillView(request: request, cache: cache)
                                // A result found from a drill-down goes above it (Request 57, S12).
                                .searchResults()
                        default:
                            ReportNavPage(nav: nav, cache: cache)
                                .searchResults()
                        }
                    }
            }
            // A report search found, with its period (Request 57).
            .onChange(of: search?.reportRequest?.id, initial: true) { _, _ in openSearched() }
        }
        .measuringSpan($span)
        .onAppear {
            // Debug builds can open a report at launch (`-open report:categories`), for screenshots.
            guard let route = LaunchRoute.open, route.hasPrefix("report:") else { return }
            LaunchRoute.open = nil
            path = [.report(String(route.dropFirst(7)), group: nil)]
        }
        .belowTopTabs(wide && split?.hinge != true)
    }

    /// Opens the report search asked for, over the period the destination names.
    private func openSearched() {
        guard let request = search?.reportRequest, case .report(let id) = request.target else { return }
        search?.reportRequest = nil
        if let from = request.args.from, let to = request.args.to { filters.range = ReportRange(preset: .custom, from: from, to: to) }
        path = [.report(id, group: nil)]
    }

    /// The report the pane is on (whatever was opened from it since), or nil on the Overview.
    private var shown: String? {
        if case .report(let id, _, _)? = path.first { return ReportInfo.find(ReportTopic.resolve(id)).report }
        return nil
    }
}

/// The reports' list on a wide window: the Overview, then the reports, the open one marked.
private struct ReportsIndex: View {
    @Environment(BudgetStore.self) private var store
    var open: String?
    var choose: (String?) -> Void

    var body: some View {
        AppList {
            Section { row(nil, String(localized: "Overview"), "square.grid.2x2") }
            Section {
                ForEach(ReportTopic.shown(store.budget)) { report in row(report.id, report.label, report.icon) }
            }
        }
        .groupedList()
    }

    private func row(_ id: String?, _ label: String, _ icon: String) -> some View {
        let selected = id == open
        return Button { choose(id) } label: {
            Label {
                Text(label).foregroundStyle(selected ? Color.urAccent : Color.primary).fontWeight(selected ? .semibold : .regular)
            } icon: {
                Image(systemName: icon).foregroundStyle(Color.urAccent)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .listRowBackground(selected ? Color.urAccent.opacity(0.12) : Color.cardBackground)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// One report pushed from another tab, as Accounts' net worth opens Net worth, with its own filters.
struct StandaloneReport: View {
    var id: String
    @State private var filters = ReportFilters()
    @State private var cache = ReportBudgetCache()

    var body: some View {
        PushedReport(nav: .report(id, group: nil), filters: filters, cache: cache)
            // What its rows link to: declared once, here, for every page opened from it.
            .navigationDestination(for: ReportNav.self) { PushedReport(nav: $0, filters: filters, cache: cache) }
    }
}

/// A report or drill-down on a stack with no path of its own; what it opens is pushed after it.
private struct PushedReport: View {
    var nav: ReportNav
    var filters: ReportFilters
    var cache: ReportBudgetCache
    @State private var next: ReportNav?

    var body: some View {
        Group {
            switch nav {
            case .report(let id, let group, let category):
                ReportPage(id: id, group: group, category: category, filters: filters, cache: cache) { next = $0 }
            case .drill(let request):
                ReportDrillView(request: request, cache: cache)
            default:
                ReportNavPage(nav: nav, cache: cache)
            }
        }
        .navigationDestination(item: $next) { PushedReport(nav: $0, filters: filters, cache: cache) }
        .searchResults()
    }
}

// MARK: Overview

extension PageWarm {
    /// Reports' overview for the budget's month, made while another tab is open, so Reports opens
    /// on its cards; `back` months before it for its arrow back.
    static func reportsOverview(_ store: BudgetStore, back: Int = 0) -> Page? {
        let month = Dates.addMonths(store.month, -back)
        return Page(name: ReportsOverview.page, scope: month, version: DayVersion(store.version), catchesUp: back == 0) {
            try await ReportsOverview.compute(store: store, month: month, cache: ReportBudgetCache())
        }
    }
}

/// The Reports tab's first page: the month the cards end at, then a card for each report with its
/// question, its headline figure and a small chart. A card's heading opens its report at the view
/// it was last on.
private struct ReportsOverview: View {
    @Environment(BudgetStore.self) private var store
    var cache: ReportBudgetCache
    /// The view each report was last on this session.
    var filters: ReportFilters
    @State private var attempt = 0
    /// The cards for the budget's month: kept for it (made ahead while another tab was open, or on
    /// an earlier visit), so the page opens on them, and worked out again in place after an edit.
    /// Another month's cards never stand in.
    @State private var overview = Loaded<ReportOverviewModel?>()
    @State private var pickingMonth = false
    /// The month under a finger on each card's small chart, by the card's report.
    @State private var picked: [String: Int] = [:]

    static let page = "reports.overview"

    var body: some View {
        AppList {
            monthSection
            if let model = overview.value {
                if let model {
                    Group {
                        ForEach(model.cards) { card in
                            Section { cardRows(card, first: card.id == model.cards.first?.id) }
                        }
                    }
                    .heldStill(overview.held)
                }
            } else if let failed = overview.error {
                Section {
                    EmptyState(title: String(localized: "Reports unavailable"), detail: failed, symbol: "exclamationmark.triangle",
                               action: String(localized: "Retry")) { attempt += 1 }
                }
            }
            if overview.value != nil, let failed = overview.error {
                // The cards stay as they were; why they couldn't be brought up to date is under them.
                Section {
                    Notice(text: failed, tone: "negative", icon: "exclamationmark.triangle.fill", action: String(localized: "Retry")) { attempt += 1 }
                }
                .listRowInsets(EdgeInsets())
                .listRowBackground(Color.clear)
            }
        }
        .groupedList()
        .tightTop()
        .environment(\.defaultMinListRowHeight, 30)
        .pageProgress(overview)
        // The forecast card runs from today, so the day is part of what the cards are of.
        .loadPage(Self.page, scope: store.month, version: DayVersion(store.version), attempt: attempt, into: $overview) { [month = store.month] in
            try await Self.compute(store: store, month: month, cache: cache)
        }
        // New figures start with no month picked.
        .onChange(of: overview.stamp) { picked = [:] }
        // Once these cards are in, the months either side are worked out too, so the arrows step
        // straight to their cards rather than through a moment of none.
        .task(id: "\(store.month)|\(store.version)|\(overview.current)") {
            guard overview.current else { return }
            await workAhead()
        }
        .sheet(isPresented: $pickingMonth) {
            MonthPickerSheet(month: store.month) { month in
                store.selectMonth(month)
                pickingMonth = false
            }
        }
    }

    private func workAhead() async {
        let owner = store.pageOwner, version = DayVersion(store.version), month = store.month
        let hidden = AmountPrivacy.shared.hidden
        for next in [Dates.addMonths(month, -1), Dates.addMonths(month, 1)] {
            // Under the scope the page asks for, hidden amounts and all (AmountPrivacy.scope).
            let scope = AmountPrivacy.scope(next, hidden: hidden)
            let kept: PageKeep.Kept<ReportOverviewModel?>? = PageKeep.shared.kept(Self.page, scope: scope, owner: owner)
            guard kept?.version != AnyHashable(version) else { continue }
            guard let model = try? await Self.compute(store: store, month: next, cache: cache), !Task.isCancelled,
                  hidden == AmountPrivacy.shared.hidden else { return }
            PageKeep.shared.keep(Self.page, scope: scope, version: version, owner: owner, model)
        }
    }

    /// The overview's cards for a month of the open budget, as it stands now.
    static func compute(store: BudgetStore, month: String, cache: ReportBudgetCache) async throws -> ReportOverviewModel? {
        let budget = store.budget
        let version = store.version
        let from = Dates.addMonths(month, -5)
        let today = Dates.today
        let filter: JSON = ["from": .string(from), "to": .string(month), "accountIds": [], "categoryIds": [], "today": .string(today)]
        let json = try await store.query("reports", filter)
        // The holdings' figures for the same months, and the forecast the Forecast report reads:
        // a card whose figures can't be had is left out.
        var portfolio: JSON?
        if ReportInfo.hasHoldings(budget) { portfolio = try? await store.query("investmentsReport", ["today": .string(today), "from": .string(from), "to": .string(month), "accountIds": []]) }
        let held = portfolio
        var savings: ReportOverviewCard?
        if SavingsReportModel.has(budget),
           let read = try? await store.query("savingsReport", ["today": .string(today), "from": .string(from), "to": .string(month), "accountIds": []]) {
            savings = SavingsReportModel.card(read, currency: store.currency, current: Dates.currentMonth)
        }
        let saved = savings
        let ahead = try? await store.query("forecast", ["today": .string(today), "through": .string(ReportMath.addMonths(day: today, ReportMath.overviewMonthsAhead)),
                                                        "accountIds": []])
        return await Task.detached(priority: .userInitiated) { () -> ReportOverviewModel? in
            let ctx = cache.get(version: version, budget: budget)
            return ReportMath.overviewModel(ReportMath.parseReport(json), ctx, portfolio: held.map { ReportMath.parsePortfolio($0) }, savings: saved,
                                            forecast: ahead.map { ReportMath.parseForecast($0) }, today: today)
        }.value
    }

    private var monthSection: some View {
        // The month the cards end at, chosen as on Android: its name opens the months, and the
        // arrows step one at a time. It sits on the page, not in a card of its own.
        Section {
            HStack(spacing: 4) {
                Button { pickingMonth = true } label: {
                    HStack(spacing: 5) {
                        Text(Dates.shortMonthLabel(store.month)).font(.title3.bold())
                        Image(systemName: "chevron.down").font(.footnote.weight(.bold))
                    }
                    .foregroundStyle(Color.primary)
                }
                .accessibilityHint("Chooses another month")
                Spacer()
                Button { store.selectMonth(Dates.addMonths(store.month, -1)) } label: {
                    Image(systemName: "chevron.backward").font(.body.weight(.semibold)).frame(width: 36, height: 32)
                }
                .accessibilityLabel("Previous month")
                Button { store.selectMonth(Dates.addMonths(store.month, 1)) } label: {
                    Image(systemName: "chevron.forward").font(.body.weight(.semibold)).frame(width: 36, height: 32)
                }
                .accessibilityLabel("Next month")
            }
            .buttonStyle(.borderless)
            .guideTarget(GuideStop(page: "reports", id: "range"))
            .listRowBackground(Color.clear)
            .listRowInsets(EdgeInsets(top: 0, leading: 6, bottom: 0, trailing: 0))
        }
    }

    /// A month picked on a small chart of two series: its name, then each series' figure.
    private func pickedMonth(_ bars: ReportMiniBarsModel, _ index: Int) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            monthCaption(bars, index)
            HStack(spacing: 16) {
                ForEach(bars.series, id: \.label) { series in
                    HStack(spacing: 6) {
                        ReportLegendKey(color: ReportPalette.color(series.color))
                        Text(index < series.texts.count ? series.texts[index] : "").font(.headline).monospacedDigit().lineLimit(1)
                    }
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(series.label)
                    .accessibilityValue(AmountPrivacy.spoken(index < series.texts.count ? series.texts[index] : ""))
                }
            }
        }
    }

    private func monthCaption(_ bars: ReportMiniBarsModel, _ index: Int) -> some View {
        Text(index < bars.titles.count ? bars.titles[index] : "").font(.subheadline).foregroundStyle(Color.secondary)
    }

    private func bigFigure(_ text: String, negative: Bool) -> some View {
        Text(amounts: text).font(.title.weight(.heavy)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.5)
            .foregroundStyle(negative ? Color.urNegative : Color.primary)
    }

    /// A card: the report's name and question, which open the report, then its headline and small chart.
    /// A card: its report's name and question (the first card's is the tour's "choose a report"),
    /// its figure and its small chart.
    @ViewBuilder private func cardRows(_ card: ReportOverviewCard, first: Bool) -> some View {
        let report = ReportTopic.find(card.id)
        let at = picked[card.id] ?? -1
        ReportCardLink(report: report, filters: filters)
        .guideTarget(first ? GuideStop(page: "reports", id: "pick") : nil)
        .accessibilityHint("Opens the full report")
        .listRowSeparator(.hidden)
        VStack(alignment: .leading, spacing: 8) {
            headline(card, at: at)
            smallChart(card, at: at)
        }
        // The card's two rows are one card: the figure sits close under the question it answers.
        .padding(.top, -10)
        .padding(.bottom, 4)
    }

    /// The card's figure and its note; a month picked on its small chart takes their place.
    @ViewBuilder private func headline(_ card: ReportOverviewCard, at: Int) -> some View {
        if let bars = card.bars, bars.labels.indices.contains(at) {
            if bars.series.count > 1 {
                pickedMonth(bars, at)
            } else if let series = bars.series.first, series.values.indices.contains(at), series.texts.indices.contains(at) {
                bigFigure(series.texts[at], negative: series.values[at] < 0)
                monthCaption(bars, at)
            }
        } else {
            bigFigure(card.figure, negative: card.negative)
            if let note = card.note {
                Text(note).font(.subheadline)
                    .foregroundStyle(card.noteTone == .none ? Color.secondary : HoldingsPage.color(card.noteTone))
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    /// The card's small chart: columns by month, one bar split into its parts, or a line ahead.
    @ViewBuilder private func smallChart(_ card: ReportOverviewCard, at: Int) -> some View {
        if let bars = card.bars {
            ReportMiniBars(model: bars, selected: at) { picked[card.id] = $0 }
                .onTapAway { if picked[card.id] != nil { picked[card.id] = nil } }
            // No key to a chart concealed while amounts are hidden, as on Android.
            if bars.series.count > 1 && !AmountPrivacy.shared.hidden {
                ReportLegendView(items: bars.series.map { ReportLegendItem(label: $0.label, color: $0.color) })
            }
        } else if let parts = card.parts {
            ReportSegmentBar(rows: parts)
            ReportLegendView(items: parts.map { ReportLegendItem(label: "\($0.label) \($0.valueText)", color: $0.color) })
        } else if let line = card.line {
            ReportLinesChart(model: line, height: 130, readout: false)
        }
    }
}

/// A card's heading on the Overview, which opens its report at the view it was last on. A view of
/// its own: it alone reads the views remembered, so a view chosen inside a report draws this
/// heading again and not the whole Overview, every card and chart of it, under the report.
private struct ReportCardLink: View {
    var report: ReportTopic
    var filters: ReportFilters

    var body: some View {
        NavigationLink(value: ReportNav.report(ReportTopic.view(of: report.id, remembered: filters.views), group: nil)) {
            VStack(alignment: .leading, spacing: 3) {
                Label(report.label, systemImage: report.icon).font(.headline).foregroundStyle(Color.urAccent)
                Text(report.question).font(.subheadline).foregroundStyle(Color.secondary)
            }
            // Its figure's row follows close under it (`cardRows`).
            .padding(.bottom, -8)
        }
    }
}

// MARK: A report

struct ReportKey: Hashable, Sendable {
    var version: Int
    var today: String
    var from: String
    var to: String
    var accounts: [String]
    var categories: [String]
    var attempt: Int
    var wealthAccounts: [String]? = nil

    /// The report's months and filters; `today` ends the calendar and says which month is still going.
    var filter: JSON {
        ["from": .string(from), "to": .string(to), "accountIds": JSON(accounts), "categoryIds": JSON(categories), "today": .string(today)]
    }
    /// The same months and accounts, as the engine's investments report takes them.
    var portfolioFilter: JSON { ["today": .string(today), "from": .string(from), "to": .string(to), "accountIds": JSON(wealthAccounts ?? accounts)] }

    /// The months and filters asked for, whatever the snapshot, as one number: what the headline
    /// figures and the ring move to when it changes (`reportFiguresFor`).
    var asked: Int {
        var hasher = Hasher()
        hasher.combine(today)
        hasher.combine(from)
        hasher.combine(to)
        hasher.combine(accounts)
        hasher.combine(categories)
        return hasher.finalize()
    }
}

/// The last few reports' figures, by their exact request (kept in `PageKeep`, so another report
/// page or a later visit has them too): stepping back to a period, or to one fetched ahead, needs
/// no new request. A request names its snapshot, so an edit misses it.
@MainActor private struct ReportFiguresCache {
    var owner: String?

    subscript(key: ReportKey) -> ReportData? {
        get { PageKeep.shared.kept("report.figures", scope: key, owner: owner, as: ReportData.self)?.value }
        nonmutating set {
            guard let newValue else { return }
            // Another snapshot's figures are never asked for again.
            PageKeep.shared.keep("report.figures", scope: key, version: key.version, owner: owner, newValue, onlyThisVersion: true)
        }
    }
}

/// The engine's investments report for the last few requests, kept as the reports' figures are:
/// the balance sheet (once an account has holdings) and the Investments reports are made of it,
/// and a period stepped to, or back to, shows at once only with it in hand too.
@MainActor private struct ReportPortfolios {
    var owner: String?

    subscript(key: ReportKey) -> Portfolio? {
        get { PageKeep.shared.kept("report.portfolio", scope: key, owner: owner, as: Portfolio.self)?.value }
        nonmutating set {
            guard let newValue else { return }
            // Another snapshot's is never asked for again.
            PageKeep.shared.keep("report.portfolio", scope: key, version: key.version, owner: owner, newValue, onlyThisVersion: true)
        }
    }
}

/// The engine's balance sheet for the last few requests, kept as the reports' figures are: a
/// period stepped to, or back to, shows at once with it in hand.
@MainActor private struct ReportSheets {
    var owner: String?

    subscript(key: ReportKey) -> ReportSheet? {
        get { PageKeep.shared.kept("report.sheet", scope: key, owner: owner, as: ReportSheet.self)?.value }
        nonmutating set {
            guard let newValue else { return }
            // Another snapshot's is never asked for again.
            PageKeep.shared.keep("report.sheet", scope: key, version: key.version, owner: owner, newValue, onlyThisVersion: true)
        }
    }
}

/// The engine's forecast for each of the pills' lengths, and the Forecast worked out from it, kept
/// as the reports' figures are: fetched and built ahead once the length on screen is in, so a tap
/// on another pill changes the page once, straight to it.
@MainActor private struct ReportForecasts {
    var owner: String?

    subscript(key: ReportForecastKey) -> ReportForecastData? {
        get { PageKeep.shared.kept("report.forecast", scope: key, owner: owner, as: ReportForecastData.self)?.value }
        nonmutating set {
            guard let newValue else { return }
            PageKeep.shared.keep("report.forecast", scope: key, version: key.version, owner: owner, newValue, onlyThisVersion: true)
        }
    }

    subscript(view key: ReportForecastViewKey) -> ReportForecastModel? {
        get { PageKeep.shared.kept("report.forecastView", scope: key, owner: owner, as: ReportForecastModel.self)?.value }
        nonmutating set {
            guard let newValue else { return }
            PageKeep.shared.keep("report.forecastView", scope: key, version: key.data.version, owner: owner, newValue, onlyThisVersion: true)
        }
    }
}

/// The months chosen and the filters ticked for the reports, as they stand at one moment.
private struct ReportFilterValues {
    var range: ReportRange?
    var accounts: Set<String>
    var categories: Set<String>

    init(_ filters: ReportFilters) {
        range = filters.range
        accounts = filters.accounts
        categories = filters.categories
    }
}

private struct ReportViewKey: Hashable {
    var data: ReportKey
    var id: String
    var options: ReportOptions
    var scope: ReportScope
    /// Amounts hidden (AmountPrivacy): a view worked out with the other setting never shows.
    var hidden = AmountPrivacy.shared.hidden

    /// What the view is of, whatever the snapshot: a view held from an earlier snapshot of this
    /// stands in while the new one is worked out; one of another period, filter or view never does.
    var shows: Shows {
        Shows(id: id, options: options, scope: scope, from: data.from, to: data.to, accounts: data.accounts, categories: data.categories, hidden: hidden)
    }

    struct Shows: Hashable {
        var id: String
        var options: ReportOptions
        var scope: ReportScope
        var from: String
        var to: String
        var accounts: [String]
        var categories: [String]
        var hidden: Bool
    }
}

private struct ReportForecastKey: Hashable {
    var version: Int
    var today: String
    var months: Int
    var accounts: [String]
    var attempt: Int
}

/// A forecast's length and accounts, whatever the snapshot: what its headline figures roll on.
private struct ReportForecastAsked: Hashable {
    var months: Int
    var accounts: [String]

    init(_ key: ReportForecastKey) {
        months = key.months
        accounts = key.accounts
    }
}

/// Savings & Deposits' months and accounts, and the day its days are counted from.
private struct ReportSavingsAsked: Hashable {
    var today: String
    var from: String
    var to: String
    var accounts: [String]

    init(_ key: ReportKey) {
        today = key.today
        from = key.from
        to = key.to
        accounts = key.accounts
    }
}

private struct ReportForecastViewKey: Hashable {
    var data: ReportForecastKey
    /// As ReportViewKey's.
    var hidden = AmountPrivacy.shared.hidden
}

private struct ReportTaskKey<Key: Hashable>: Hashable {
    var key: Key
    var active: Bool
}

/// A filter as a pill that opens its choices.
private struct ReportChip: View {
    var title: String
    var text: String
    var icon: String
    var active: Bool

    var body: some View {
        HStack(spacing: 5) {
            Image(systemName: icon).imageScale(.small)
            Text(text).lineLimit(1)
            Image(systemName: "chevron.down").imageScale(.small).font(.caption.weight(.bold))
        }
        .font(.subheadline.weight(.semibold))
        .foregroundStyle(active ? Color.urAccent : Color.primary)
        .padding(.horizontal, 12)
        .padding(.vertical, 8)
        .background(active ? Color.urAccent.opacity(0.14) : Color.cardBackground, in: Capsule())
        .contentShape(Capsule())
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(title): \(AmountPrivacy.spoken(text))")
    }
}

/// The page title opens the other reports.
private struct ReportTitleMenu: ViewModifier {
    var enabled: Bool
    /// The report the page is on.
    var current: String
    /// The reports the budget has something for.
    var reports: [ReportTopic]
    var choose: (String) -> Void

    func body(content: Content) -> some View {
        if enabled {
            content.toolbarTitleMenu {
                ForEach(reports) { report in
                    Button { choose(report.id) } label: {
                        Label(report.label, systemImage: report.id == current ? "checkmark" : report.icon)
                    }
                }
            }
        } else {
            content
        }
    }
}

/// The report last worked out on the spot (`ReportPage.peek`): the page asks as it's drawn and
/// again as it keeps the report, and the answer is worked out once.
private final class ReportMemo {
    var key: ReportViewKey?
    var value: ReportBody??
}

/// One report, at one of its views: the switch between its views, its filters behind one chip,
/// its figures for exactly those filters and this snapshot, and the way to the transactions
/// behind them. While new figures load, the last ones stay on screen, dimmed.
/// The Investments reports read the engine's investments report in place of the reports' figures,
/// as the forecast reads its own; the balance sheet reads both when the budget has holdings.
private struct ReportPage: View {
    @Environment(BudgetStore.self) private var store
    var group: String?
    /// The category open on its subcategories, from its group's page or the list of every category.
    var category: String?
    var filters: ReportFilters
    var cache: ReportBudgetCache
    /// Beside the reports' list: the title menu's choice of another report replaces this page (by
    /// the view that report opens on), where on a phone it changes in place.
    var switchTo: ((String) -> Void)?
    var navigate: (ReportNav) -> Void

    /// The view shown: the id of one of the report bodies.
    @State private var id: String
    @State private var attempt = 0
    @State private var reportDay = Dates.today
    @State private var context: ReportBudget?
    @State private var data: ReportScoped<ReportKey, ReportData>?
    @State private var failure: ReportScoped<ReportKey, String>?
    @State private var shown: ReportScoped<ReportViewKey, ReportBody?>?
    @State private var memo = ReportMemo()
    /// The months and filters as they stood when the page went off screen (a group's page or the
    /// transactions behind a figure pushed over it, another tab in front); nil on screen. A page
    /// pushed over this one shares its months and filters, and each period stepped or account
    /// ticked there would have this one work its report out, and lay its list out, behind the page
    /// in use. Off screen it stays with these, and catches up as it comes back (`comeBack`).
    @State private var away: ReportFilterValues?
    @State private var byGroup = true
    /// Spending by category in place of by group: kept, as it is how someone likes to read the ring.
    @AppStorage("reports.byCategory") private var byCategory = false
    /// The months for the strip over the report, when they aren't the report's own.
    @State private var strip: ReportScoped<ReportKey, [ReportMonth]>?
    /// The figures on screen have been waiting on new ones for a moment: only then do they dim and
    /// the spinner show, so stepping through periods that load quickly never flickers.
    @State private var slow = false
    @State private var choosingPeriod = false
    @State private var chartAccounts: [String: Int]?
    @State private var payeeQuery = ""
    @State private var ahead = 6
    @State private var forecastData: ReportScoped<ReportForecastKey, ReportForecastData>?
    @State private var forecastFailure: ReportScoped<ReportForecastKey, String>?
    @State private var forecastShown: ReportScoped<ReportForecastViewKey, ReportForecastModel>?
    @State private var portfolio: ReportScoped<ReportKey, Portfolio>?
    @State private var portfolioFailure: ReportScoped<ReportKey, String>?
    @State private var sheet: ReportScoped<ReportKey, ReportSheet>?
    @State private var sheetFailure: ReportScoped<ReportKey, String>?
    /// Savings & Deposits, for the months and accounts in force; nil in it on any other report.
    @State private var savings = Loaded<SavingsReportModel?>()
    @State private var liquidity = Loaded<LiquidityModel?>()
    @State private var choosingFilters = false
    /// Export CSV was chosen in the filters' sheet: the file is asked for once the sheet has closed.
    @State private var exportAsked = false
    @State private var editingEveryday = false
    @State private var editingIncome = false
    @State private var exportFile: TextFile?
    @State private var exportName = "urbudget-report.csv"
    @State private var exporting = false
    /// Asks before the file leaves while amounts are hidden (AmountPrivacy).
    @State private var realValues: RealValuesRequest?
    @State private var exportError: String?

    init(id: String, group: String?, category: String? = nil, filters: ReportFilters, cache: ReportBudgetCache, switchTo: ((String) -> Void)? = nil,
         navigate: @escaping (ReportNav) -> Void) {
        _id = State(initialValue: ReportTopic.resolve(id))
        self.group = group
        self.category = category
        self.filters = filters
        self.cache = cache
        self.switchTo = switchTo
        self.navigate = navigate
    }

    private var figures: ReportFiguresCache { ReportFiguresCache(owner: store.pageOwner) }
    private var forecasts: ReportForecasts { ReportForecasts(owner: store.pageOwner) }
    /// The Forecast's pills: how many months ahead it looks.
    private static let forecastLengths = [3, 6, 12]
    private var portfolios: ReportPortfolios { ReportPortfolios(owner: store.pageOwner) }
    private var sheets: ReportSheets { ReportSheets(owner: store.pageOwner) }
    /// The months chosen and the filters ticked that the page goes by: the reports' shared ones
    /// on screen, and off screen the ones it went with (`away`). Everything the page draws or
    /// asks for reads them here, so that off screen it doesn't follow the shared ones at all.
    private var inForce: ReportFilterValues { away ?? ReportFilterValues(filters) }
    private var info: ReportInfo { ReportInfo.find(id) }
    /// The report this view belongs to.
    private var topic: ReportTopic { ReportTopic.find(info.report) }
    private var isForecast: Bool { id == "forecast" }
    private var isInvestments: Bool { info.report == ReportTopic.investments }
    private var isSavings: Bool { id == ReportTopic.savings }
    /// The whole budget's, from today: it takes no months and no filters.
    private var isLiquidity: Bool { id == ReportTopic.liquidity }
    /// Allocation is today's holdings and the forecast runs from today: neither takes a range of months.
    private var takesRange: Bool { !isForecast && !isLiquidity && id != "allocation" }
    private var hasHoldings: Bool { ReportInfo.hasHoldings(store.budget) }
    /// The Investments reports are made of the engine's investments report, and Net worth splits
    /// its change with it.
    private var wantsPortfolio: Bool { isInvestments || (id == "networth" && hasHoldings) }
    /// The balance sheet is made of the engine's balance sheet alone.
    private var isSheet: Bool { id == "balance" }
    /// The months in force: those chosen, else the budget's month for a view with the strip of
    /// months over it, and the twelve ending with it for the rest.
    private var range: ReportRange { range(for: id) }
    private func range(for view: String) -> ReportRange {
        inForce.range ?? ReportMath.defaultRange(month: store.month, today: Dates.currentMonth, single: ReportMath.showsStrip(view))
    }
    /// A page of one group or one category, which has no other views to switch to.
    private var inside: Bool { group != nil || category != nil }
    private var options: ReportOptions { ReportOptions(group: group, category: category, flat: byCategory, byGroup: byGroup, chartAccounts: chartAccounts) }
    /// The views with the strip of months over them; with a group or category open on the Category
    /// view, the strip is of its spending.
    private var showsStrip: Bool { ReportMath.showsStrip(id) }

    /// The request for the strip's twelve months, under the report's own filters.
    private func stripKey(_ key: ReportKey) -> ReportKey {
        let window = ReportMath.stripWindow(from: key.from, to: key.to, today: String(key.today.prefix(7)))
        return ReportKey(version: key.version, today: key.today, from: window.from, to: window.to, accounts: key.accounts, categories: key.categories, attempt: key.attempt)
    }

    private func currentKey() -> ReportKey { dataKey(for: id) }

    /// The figures one of the report's views asks for. Reports that don't split by category
    /// ignore the Categories filter.
    private func dataKey(for view: String) -> ReportKey {
        let thisMonth = String(reportDay.prefix(7))
        let chosen = inForce
        // All dates has no months of its own: it runs from the first month with anything in it,
        // as the budget stands (read for this snapshot where it has been, else as last read), to
        // this month.
        let earliest = (cache.peek(version: store.version) ?? context)?.earliestMonth ?? thisMonth
        let months = ReportMath.months(of: range(for: view), earliest: earliest, today: thisMonth)
        // Wealth applies the net-worth exclusion before the engine merges positions.
        // A missing intersection must not be encoded as the API's "all accounts".
        let wealth: [String]? = view == "balance" || view == "networth" ? ReportMath.wealthAccounts(store.budget, chosen: chosen.accounts) : nil
        return ReportKey(version: store.version, today: reportDay, from: months.from, to: months.to, accounts: chosen.accounts.sorted(),
                         categories: ReportInfo.find(view).categories ? chosen.categories.sorted() : [], attempt: attempt, wealthAccounts: wealth)
    }

    private func scope(_ key: ReportKey) -> ReportScope {
        ReportScope(from: key.from, to: key.to, accounts: Set(key.accounts), someCategories: !key.categories.isEmpty, today: key.today,
                    weekStart: ReportMath.localeWeekStart())
    }

    private var forecastKey: ReportForecastKey {
        ReportForecastKey(version: store.version, today: Dates.today, months: ahead, accounts: inForce.accounts.sorted(), attempt: attempt)
    }

    /// The accounts to choose from: only those with holdings for the Investments reports, else
    /// in the groups the engine's `accountView` puts them in.
    private var accountGroups: [ReportFilterGroup] {
        guard let context else { return [] }
        if isInvestments { return ReportMath.holdingsFilterGroups(context) }
        if isSavings { return SavingsReportModel.filterGroups(store.budget) }
        let read = AccountsKeep.shared.latest(store)?.accounts ?? []
        let groups = Dictionary(read.map { ($0.id, isForecast && $0.type == "termDeposit" ? "tracking" : $0.reportGroup) }, uniquingKeysWith: { first, _ in first })
        return ReportMath.accountFilterGroups(context, groups: groups, budgetOnly: isForecast)
    }

    /// Why this report's figures couldn't be had, for exactly these filters.
    private func problem(_ key: ReportKey) -> String? {
        if isSheet { return sheetFailure?.forScope(key) }
        if isSavings { return savings.error }
        if isLiquidity { return liquidity.error }
        return isInvestments ? portfolioFailure?.forScope(key) : failure?.forScope(key)
    }

    /// Whether everything this report is built from has arrived for these filters. Net worth goes
    /// ahead without the investments report when that can't be had.
    private func figuresReady(_ key: ReportKey) -> Bool {
        if isSavings || isLiquidity { return false }
        if isSheet { return sheet?.scope == key }
        let held = portfolio?.scope == key
        if isInvestments { return held }
        if wantsPortfolio { return data?.scope == key && (held || portfolioFailure?.scope == key) }
        return data?.scope == key
    }
    private var categoryGroups: [ReportFilterGroup] { context.map(ReportMath.categoryFilterGroups) ?? [] }

    /// The accounts in force, in words: all of them, one's name, or how many.
    private var accountLabel: String {
        ReportMath.filterSummary(accountGroups, inForce.accounts,
                                 allLabel: isForecast ? String(localized: "All budget accounts") : String(localized: "All accounts"),
                                 several: { String(localized: "\($0) accounts", locale: .app) })
    }

    private var categoryLabel: String {
        ReportMath.filterSummary(categoryGroups, inForce.categories, allLabel: String(localized: "All categories"),
                                 several: { String(localized: "\($0) categories", locale: .app) })
    }

    /// Another report, from the title menu: at the view it was last on.
    private func open(_ report: String) {
        let view = ReportTopic.view(of: report, remembered: filters.views)
        if let switchTo { switchTo(view) } else { choose(view) }
    }

    /// Another view, from the switch or the title menu. Its own choices start afresh, as the
    /// desktop's do, and where its figures are in hand it is worked out here, before the page is
    /// drawn again: the page then changes once, from one view straight to the other. Left to
    /// `onChange`, the page was drawn first with no report at all and then again with the new one.
    private func choose(_ view: String) {
        guard view != id else { return }
        id = view
        byGroup = true
        chartAccounts = nil
        payeeQuery = ""
        ahead = 6
        exportError = nil
        remember(view)
        if view == "forecast" { takeForecast(months: ahead) }
        let key = dataKey(for: view)
        showAtOnce(ReportViewKey(data: key, id: view, options: ReportOptions(group: group, category: category, flat: byCategory, byGroup: true, chartAccounts: nil),
                                 scope: scope(key)))
    }

    /// Another length from the Forecast's pills. With it in hand (built ahead, or its figures
    /// fetched ahead and worked out here) the page changes once, straight to it, in the same tap;
    /// otherwise the forecast on screen stays, held, until it's in. (It was taken away for the
    /// wait, and the page emptied and filled again on every tap.)
    private func showForecast(months: Int) {
        guard months != ahead else { return }
        ahead = months
        takeForecast(months: months)
    }

    /// The forecast for this length made the page's, where it's in hand.
    private func takeForecast(months: Int) {
        var key = forecastKey
        key.months = months
        let viewKey = ReportForecastViewKey(data: key)
        guard forecastShown?.scope != viewKey, key.version == store.version else { return }
        let figures = forecastData?.forScope(key) ?? forecasts[key]
        if let figures, forecastData?.scope != key { forecastData = ReportScoped(scope: key, value: figures) }
        if let model = forecasts[view: viewKey] ?? figures.flatMap({ figures in
            cache.peek(version: key.version).map { ReportMath.forecastView(figures, $0, accounts: Set(key.accounts), months: key.months, start: key.today) }
        }) {
            forecastShown = ReportScoped(scope: viewKey, value: model)
            forecasts[view: viewKey] = model
        }
    }

    /// A choice made inside a view (its Group or Category switch, an account ticked on a chart):
    /// the report for it is worked out before the page is drawn again, as `choose` does for a
    /// view, so the rows on screen change in place and are not taken away and put back.
    private func showNow(_ change: (inout ReportOptions) -> Void) {
        var chosen = options
        change(&chosen)
        let key = currentKey()
        showAtOnce(ReportViewKey(data: key, id: id, options: chosen, scope: scope(key)))
    }

    /// The report opens on this view the next time, this session. Said only when it changes: the
    /// Overview's headings are drawn again when it is.
    private func remember(_ view: String) {
        let report = ReportInfo.find(view).report
        if !inside, filters.views[report] != view { filters.views[report] = view }
    }

    /// Back on screen: the page goes by the reports' shared months and filters again. Whatever
    /// changed behind it shows as it is in the first frame back, as a page opening would, and not
    /// as a move from what it showed before.
    private func comeBack() {
        guard away != nil else { return }
        var transaction = Transaction(animation: nil)
        transaction.disablesAnimations = true
        withTransaction(transaction) { away = nil }
    }

    private func exportIfAsked() {
        guard exportAsked else { return }
        exportAsked = false
        export(currentKey())
    }

    var body: some View {
        let key = currentKey()
        let viewKey = ReportViewKey(data: key, id: id, options: options, scope: scope(key))
        let forecastViewKey = ReportForecastViewKey(data: forecastKey)
        ScrollViewReader { proxy in
            content(key: key, viewKey: viewKey, proxy: proxy)
        }
        .navigationTitle(categoryName ?? group.map(ReportMath.groupLabel) ?? topic.label)
        .inlineTitle()
        .modifier(ReportTitleMenu(enabled: !inside, current: topic.id, reports: ReportTopic.shown(store.budget)) { next in open(next) })
        .toolbar { toolbar(key: key, viewKey: viewKey) }
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.significantTimeChangeNotification)) { _ in reportDay = Dates.today }
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.didBecomeActiveNotification)) { _ in reportDay = Dates.today }
        .onChange(of: viewKey, initial: true) { _, viewKey in showAtOnce(viewKey) }
        // The Forecast too: one kept from an earlier visit, or for the accounts just chosen, shows
        // at once, not after a frame of nothing.
        .onChange(of: forecastViewKey, initial: true) { _, viewKey in if isForecast { takeForecast(months: viewKey.data.months) } }
        // The budget replaced whole under the report: nothing worked out for what it was stays.
        .onChange(of: store.pageOwner) {
            shown = nil
            data = nil
            strip = nil
            portfolio = nil
            sheet = nil
            forecastData = nil
            forecastShown = nil
        }
        .task(id: store.version) { await loadContext() }
        // The accounts filter's groups (`accountView`), read once for the snapshot with every page.
        .task(id: store.version) { await AccountsKeep.shared.load(store) }
        .task(id: ReportTaskKey(key: key, active: !isForecast && !isInvestments && !isSheet && !isSavings && !isLiquidity)) { await loadData(key) }
        .task(id: ReportTaskKey(key: key, active: wantsPortfolio)) { await loadPortfolio(key) }
        .task(id: ReportTaskKey(key: key, active: isSheet)) { await loadSheet(key) }
        .loadPage("report.savings", scope: isSavings ? ReportSavingsAsked(key) : nil, version: key.version, attempt: attempt, into: $savings) {
            isSavings ? try await SavingsReportModel.load(store, key.portfolioFilter) : nil
        }
        .loadPage("report.liquidity", scope: isLiquidity, version: DayVersion(store.version), attempt: attempt, into: $liquidity) {
            isLiquidity ? try await LiquidityModel.load(store) : nil
        }
        .task(id: ReportTaskKey(key: stripKey(key), active: showsStrip && stripKey(key) != key)) { await loadStrip(stripKey(key)) }
        .task(id: ReportTaskKey(key: viewKey, active: figuresReady(key))) { await buildView(viewKey) }
        .task(id: ReportTaskKey(key: key, active: fetchesAhead(key))) { await fetchAhead(key) }
        .whenSlow(waiting(key, viewKey: viewKey), $slow, after: .milliseconds(250))
        .task(id: ReportTaskKey(key: forecastKey, active: isForecast)) { await loadForecast(forecastKey) }
        .task(id: ReportTaskKey(key: forecastViewKey, active: isForecast && forecastData?.scope == forecastKey)) { await buildForecast(forecastViewKey) }
        .onAppear {
            remember(id)
            comeBack()
        }
        // What it goes by while it's away: the months and filters it was last drawn with.
        .onDisappear { away = inForce }
        .sheet(isPresented: $choosingFilters, onDismiss: exportIfAsked) {
            ReportFiltersSheet(filters: filters, accountGroups: accountGroups, accountLabel: accountLabel,
                               categoryGroups: info.categories ? categoryGroups : nil,
                               categoryLabel: categoryLabel, export: isForecast ? nil : { exportAsked = true })
        }
        .sheet(isPresented: $choosingPeriod) {
            ReportPeriodSheet(filters: filters, range: ReportRange(preset: range.preset, from: key.from, to: key.to),
                              earliest: context?.earliestMonth ?? Dates.currentMonth)
        }
        .sheet(isPresented: $editingEveryday) {
            ReportEverydaySheet(current: forecastShown?.value.everyday ?? 0) { try await setForecast(["everyday": $0.map(JSON.int) ?? .null]) }
        }
        .sheet(isPresented: $editingIncome) {
            ReportIncomeSheet(expected: forecastShown?.value.expected, payday: forecastShown?.value.payday ?? 0) { try await setForecast($0) }
        }
        .realValuesConfirmation($realValues)
        .fileExporter(isPresented: $exporting, document: exportFile, contentType: .commaSeparatedText, defaultFilename: exportName) { result in
            if case .failure(let error) = result { exportError = error.localizedDescription }
        }
    }

    @ViewBuilder private func content(key: ReportKey, viewKey: ReportViewKey, proxy: ScrollViewProxy) -> some View {
        let match = shown?.scope.shows == viewKey.shows
        // Another period, filter or view than the one on screen is asked for: where its figures
        // are in hand it is worked out and drawn here and now. Drawn first without it, the page
        // lost its report for a moment, and a list that loses its rows is back at its top.
        let fresh: ReportBody?? = match || isForecast || isSavings || isLiquidity ? nil : peek(viewKey)
        let report: ReportBody? = match ? (shown?.value ?? nil) : (fresh ?? nil)
        let stale = report != nil && shown?.scope != viewKey
        let failed = problem(key)
        // Where they have to be fetched, the view's last report keeps its place meanwhile, unseen:
        // the page keeps its length, and no figure of the last period shows under this one's name.
        let saved: SavingsReportModel? = isSavings ? (savings.value ?? nil) : nil
        let part = depositsPart(key)
        let cash: LiquidityModel? = isLiquidity ? (liquidity.value ?? nil) : nil
        let empty = report == nil && saved == nil && cash == nil
        let standIn: ReportBody? = !match && fresh == nil && failed == nil && !isForecast && !isLiquidity && shown?.scope.id == viewKey.id
            && shown?.scope.options == viewKey.options ? (shown?.value ?? nil) : nil
        AppList {
            filterSection(key)
            notice(key)
            if let failed, !isForecast {
                if empty {
                    Section {
                        EmptyState(title: String(localized: "Report unavailable"), detail: failed, symbol: "exclamationmark.triangle",
                                   action: String(localized: "Retry report")) { attempt += 1 }
                    }
                } else {
                    // The last good figures stay, with why they couldn't be brought up to date.
                    Section {
                        Notice(text: failed, tone: "negative", icon: "exclamationmark.triangle.fill", action: String(localized: "Retry report")) { attempt += 1 }
                    }
                    .listRowInsets(EdgeInsets())
                    .listRowBackground(Color.clear)
                }
            }
            if let exportError {
                Section { FormErrorView(message: exportError) }
            }
            if isForecast {
                forecastContent
            } else if isSavings {
                if let saved {
                    SavingsReportBody(model: saved) { .holdings($0) }
                        .environment(\.reportFiguresFor, key.asked)
                        .heldStill(savings.held)
                }
            } else if isLiquidity {
                if let cash { LiquidityBody(model: cash).heldStill(liquidity.held) }
            } else if let figures = report ?? standIn {
                // Held while this snapshot's figures are worked out; the page's again if that fails.
                ReportBodyView(report: figures, actions: actions(key, proxy: proxy),
                               byGroup: Binding(get: { byGroup }, set: { value in
                                   byGroup = value
                                   showNow { $0.byGroup = value }
                               }),
                               byCategory: Binding(get: { byCategory }, set: { value in
                                   byCategory = value
                                   showNow { $0.flat = value }
                               }),
                               payees: payees(figures), payeeQuery: $payeeQuery)
                    // The same view throughout, whatever the period, filters or snapshot: what was
                    // pinned, picked or opened in it stays while it is still among the figures.
                    .opacity(report == nil ? 0 : 1)
                    .accessibilityHidden(report == nil)
                    .environment(\.reportUnseen, report == nil)
                    // Another period or filter under the same view: its headline figures and its
                    // ring move to the new ones, of their own accord. The rows are drawn plainly.
                    .environment(\.reportFiguresFor, key.asked)
                    .heldStill(report == nil || (stale && failed == nil))
            } else if failed == nil && part == nil && (shown?.scope == viewKey || fresh != nil) {
                Section {
                    ContentUnavailableView("No figures for these months", systemImage: "chart.bar.xaxis",
                                           description: Text("Choose another range or clear the filters."))
                }
            }
            // The certificates' own part, alone where no investment account is in the report.
            if let part { DepositsPartSection(model: part) { .holdings($0) } }
        }
        .groupedList()
        .pageProgress(updating: slow && waiting(key, viewKey: viewKey) && (isForecast ? forecastShown != nil : !empty),
                      starting: slow && waiting(key, viewKey: viewKey) && !isForecast && empty)
    }

    /// The certificates of the accounts in force, beside an Investments report: for these very
    /// months and accounts, from the snapshot before while an edit's is worked out.
    private func depositsPart(_ key: ReportKey) -> DepositsPartModel? {
        guard isInvestments else { return nil }
        let held = portfolio.flatMap { $0.scope.asked == key.asked ? $0.value : nil } ?? portfolios[key]
        return held?.deposits.flatMap { DepositsPartModel($0, view: id, currency: store.currency) }
    }

    @ToolbarContentBuilder private func toolbar(key: ReportKey, viewKey: ReportViewKey) -> some ToolbarContent {
        ToolbarItemGroup(placement: .trailingBar) {
            BudgetActionsMenu()
        }
    }

    /// The switch between the report's views; the period, with the arrows that step it and, over
    /// the views that say where a period's spending went, the strip of months; then the one filter
    /// chip, which says which accounts and categories are in force and opens them and the export.
    private func filterSection(_ key: ReportKey) -> some View {
        // Liquidity only where certificates back the budget, or to leave it by once none does.
        let views = topic.views.filter { $0.id != ReportTopic.liquidity || isLiquidity || store.budget?.backsBudget == true }
        let chosen = inForce
        let narrowed = info.categories && !chosen.categories.isEmpty
        let label = ReportMath.filterLabel(range: nil, accounts: accountLabel, categories: narrowed ? categoryLabel : nil)
        // What moved into or out of investments in these exact filters' figures, which Spending and Income leave out.
        let invested: Int64 = topic.leavesOutInvested ? (data?.forScope(key)?.invested ?? 0) : 0
        let investedNote = ReportMath.investedNote(invested, currency: store.currency)
        return Section {
            if !inside && views.count > 1 {
                Picker("View", selection: Binding(get: { id }, set: { choose($0) })) {
                    ForEach(views) { view in Text(view.label).tag(view.id) }
                }
                .pickerStyle(.segmented)
                .listRowInsets(EdgeInsets())
                .listRowBackground(Color.clear)
                .listRowSeparator(.hidden)
            }
            if takesRange { periodRows(key) }
            if !isLiquidity {
                Button { choosingFilters = true } label: {
                    ReportChip(title: String(localized: "Filters"), text: label, icon: "line.3.horizontal.decrease.circle",
                               active: !chosen.accounts.isEmpty || narrowed)
                }
                .buttonStyle(.plain)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.vertical, 2)
                .listRowInsets(EdgeInsets())
                .listRowBackground(Color.clear)
                .listRowSeparator(.hidden)
            }
            if let investedNote {
                Text(investedNote)
                    .font(.footnote)
                    .foregroundStyle(Color.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .listRowInsets(EdgeInsets(top: 0, leading: 4, bottom: 2, trailing: 4))
                    .listRowBackground(Color.clear)
                    .listRowSeparator(.hidden)
            }
        } footer: {
            Text(info.blurb)
        }
    }

    /// The period's name, which opens the other periods, and the arrows to the one before and
    /// after; under them, where the view has it, the strip of months.
    @ViewBuilder private func periodRows(_ key: ReportKey) -> some View {
        let today = Dates.currentMonth
        let shown = ReportRange(preset: range.preset, from: key.from, to: key.to)
        let earliest = context?.earliestMonth ?? today
        let steps = ReportMath.periodKind(shown) != .all
        ReportPeriodBar(label: ReportMath.periodLabel(shown), at: shown.from, steps: steps,
                        back: ReportMath.stepPeriod(shown, by: -1, today: today, earliest: earliest).map { previous in { filters.range = previous } },
                        forward: ReportMath.stepPeriod(shown, by: 1, today: today, earliest: earliest).map { next in { filters.range = next } },
                        choose: { choosingPeriod = true })
            .listRowInsets(EdgeInsets(top: 0, leading: 4, bottom: 0, trailing: 0))
            .listRowBackground(Color.clear)
            .listRowSeparator(.hidden)
        if showsStrip {
            let wanted = stripKey(key)
            // The report's own months when they are the strip's; while new ones load, the last stay, dimmed.
            let current = wanted == key ? data?.forScope(key)?.months : strip?.forScope(wanted)
            Group {
                if let months = current ?? strip?.value, let context {
                    ReportMonthStrip(model: ReportMath.stripModel(months, context, from: key.from, to: key.to, today: today,
                                                                  group: id == "categories" ? group : nil, category: category)) { month in
                        filters.range = ReportMath.period(.month, containing: month, today: today)
                    }
                    .opacity(current == nil ? 0.55 : 1)
                } else {
                    Color.clear.frame(height: key.from == key.to ? 86 : 62)
                }
            }
            .listRowInsets(EdgeInsets(top: 2, leading: 4, bottom: 4, trailing: 4))
            .listRowBackground(Color.clear)
            .listRowSeparator(.hidden)
        }
    }

    /// "12.00 of spending still needs a category…", for the notice above a report.
    private func uncategorizedText(_ amount: Int64) -> String {
        let text = money(amount, store.currency)
        return String(localized: "\(text) of spending still needs a category. It is included in these totals.")
    }

    @ViewBuilder private func notice(_ key: ReportKey) -> some View {
        let amount = info.categories ? (data?.forScope(key)?.categories[ReportMath.uncategorized] ?? 0) : 0
        if amount != 0 {
            Section {
                Notice(text: uncategorizedText(amount), icon: "exclamationmark.triangle.fill", action: String(localized: "Review")) {
                    navigate(.drill(drillRequest(key, ReportDrillTarget(title: ReportMath.needsCategory, dimension: "category", key: ReportMath.uncategorized))))
                }
                .listRowInsets(EdgeInsets())
                .listRowBackground(Color.clear)
            }
        }
    }

    private var forecastContent: some View {
        let key = forecastKey
        let failed = forecastFailure?.forScope(key)
        // A forecast of these accounts from today stands in while this one is worked out again,
        // whatever its length: the page keeps its tiles, chart and rows, and doesn't empty.
        let held = forecastShown.flatMap { held in
            held.scope.data.today == key.today && held.scope.data.accounts == key.accounts && held.scope.hidden == AmountPrivacy.shared.hidden ? held : nil
        }
        let stale = held != nil && held?.scope.data != key
        return ReportForecastBody(model: held?.value, stale: stale, slow: slow, error: failed,
                                  ahead: Binding(get: { ahead }, set: { showForecast(months: $0) }),
                                  retry: { attempt += 1 }, editEveryday: { editingEveryday = true },
                                  useSuggested: { Task { try? await setForecast(["everyday": .null]) } }, editIncome: { editingIncome = true })
            // Another length or other accounts: the headline figures roll to the new ones, as
            // another period's do. An edit's new figures are drawn plainly.
            .environment(\.reportFiguresFor, held.map { ReportForecastAsked($0.scope.data).hashValue } ?? 0)
    }

    /// A category opened for one month (Over time's pinned month) reads that month's lines, breakdown and
    /// export alone; every other drill reads the report's months.
    private func drillRequest(_ key: ReportKey, _ target: ReportDrillTarget) -> ReportDrillRequest {
        let months = ReportMath.drillMonths(target)
        return ReportDrillRequest(from: months?.from ?? key.from, to: months?.to ?? key.to, accounts: key.accounts, categories: key.categories, target: target)
    }

    private func actions(_ key: ReportKey, proxy: ScrollViewProxy) -> ReportActions {
        ReportActions(
            drill: { .drill(drillRequest(key, $0)) },
            navigate: navigate,
            // The page works its statement out when it opens, from the budget as it is then.
            statement: { .statement(ReportStatementRequest(month: $0, accounts: key.accounts)) },
            toggleChart: { toggleChart($0, key: key) },
            scrollTo: { target in withAnimation { proxy.scrollTo(target, anchor: .top) } })
    }

    private func payees(_ report: ReportBody) -> [ReportPayeeRow] {
        guard case .payees(let model) = report else { return [] }
        let query = payeeQuery.trimmingCharacters(in: .whitespaces)
        return query.isEmpty ? model.rows : model.rows.filter { $0.label.localizedCaseInsensitiveContains(query) }
    }

    private func toggleChart(_ account: String, key: ReportKey) {
        guard case .balances(let model)? = shown?.value ?? nil, let figures = data?.forScope(key) else { return }
        let ctx = cache.get(version: key.version, budget: store.budget)
        let chosen = ReportMath.toggleChartAccount(model.chosen, eligible: ReportMath.balanceAccounts(figures, ctx, accounts: Set(key.accounts)), id: account)
        chartAccounts = chosen
        showNow { $0.chartAccounts = chosen }
    }

    private var categoryName: String? {
        category.map { store.budget?.row("categories", id: $0)?.text("name") ?? $0 }
    }

    /// The engine writes the CSV for these exact filters, then the system asks where to save it.
    /// The Investments reports have a CSV of their own, and so has a category open on its
    /// subcategories: those, by month.
    private func export(_ key: ReportKey) {
        exportError = nil
        let investments = isInvestments
        let method = isSavings ? "savingsCsv" : investments ? "investmentsCsv" : category != nil ? "subcategoryCsv" : "reportCsv"
        let params = investments || isSavings ? key.portfolioFilter : category.map {
            ReportMath.subcategoryRequest(from: key.from, to: key.to, accounts: key.accounts, categories: key.categories, parent: $0)
        } ?? key.filter
        let name = isSavings ? "savings" : investments ? "investments" : category != nil ? "subcategories" : "report"
        Task {
            do {
                let csv = try await store.query(method, params)
                guard key == currentKey() else { return }
                exportFile = TextFile(data: Data(csv.string.utf8))
                exportName = "urbudget-\(name)-\(key.from)-\(key.to).csv"
                RealValuesRequest.ask(.export, into: $realValues) { exporting = true }
            } catch {
                if key == currentKey() { exportError = error.localizedDescription }
            }
        }
    }

    /// The view for these figures, worked out here and now where everything it's made of is in
    /// hand (figures fetched before or ahead, the budget already read): a period stepped to or a
    /// choice made shows at once, with no frame of nothing (or of the last period) between.
    /// Otherwise the one kept from an earlier visit stands in, held, while the tasks below work
    /// this one out.
    private func showAtOnce(_ viewKey: ReportViewKey) {
        guard !isForecast, !isSavings, !isLiquidity, shown?.scope != viewKey else { return }
        if let built = buildNow(viewKey) {
            let sameView = shown.map { $0.scope.id == viewKey.id && $0.scope.options == viewKey.options } ?? false
            // Another period of the same view moves to its figures. Anything else is set plainly,
            // with whatever else was chosen in the same tap, so the page is drawn for them once.
            if sameView {
                withAnimation(.smooth(duration: 0.45)) { shown = ReportScoped(scope: viewKey, value: built) }
            } else {
                shown = ReportScoped(scope: viewKey, value: built)
            }
            keepShown(owner: store.pageOwner)
        } else if shown?.scope.shows != viewKey.shows,
                  let kept: PageKeep.Kept<ReportScoped<ReportViewKey, ReportBody?>> = PageKeep.shared.kept("report.view", scope: viewKey.shows, owner: store.pageOwner) {
            var transaction = Transaction(animation: nil)
            transaction.disablesAnimations = true
            withTransaction(transaction) { shown = kept.value }
        }
    }

    private func buildNow(_ viewKey: ReportViewKey) -> ReportBody?? {
        guard let built = peek(viewKey) else { return nil }
        // Figures kept from before or fetched ahead become the page's, and with them in hand an
        // earlier failure to fetch them has nothing left to say.
        if data?.scope != viewKey.data, let kept = figures[viewKey.data] {
            data = ReportScoped(scope: viewKey.data, value: kept)
            if failure?.scope == viewKey.data { failure = nil }
        }
        if wantsPortfolio, portfolio?.scope != viewKey.data, let kept = portfolios[viewKey.data] {
            portfolio = ReportScoped(scope: viewKey.data, value: kept)
            if portfolioFailure?.scope == viewKey.data { portfolioFailure = nil }
        }
        if isSheet, sheet?.scope != viewKey.data, let kept = sheets[viewKey.data] {
            sheet = ReportScoped(scope: viewKey.data, value: kept)
            if sheetFailure?.scope == viewKey.data { sheetFailure = nil }
        }
        return .some(built)
    }

    /// The report for these figures where everything it's made of is in hand, worked out on the
    /// spot; nil where something has to be fetched first. It changes nothing of the page's, so
    /// the page can ask as it's drawn.
    private func peek(_ viewKey: ReportViewKey) -> ReportBody?? {
        if memo.key == viewKey { return memo.value }
        guard viewKey.data.version == store.version, let context = cache.peek(version: viewKey.data.version) else { return nil }
        // The investments report, the page's own or one kept from before or fetched ahead.
        let held = portfolio?.forScope(viewKey.data) ?? (wantsPortfolio ? portfolios[viewKey.data] : nil)
        let built: ReportBody?
        if viewKey.id == "balance" {
            guard let held = sheet?.forScope(viewKey.data) ?? sheets[viewKey.data] else { return nil }
            built = .balance(ReportMath.balanceSheetView(held, context, current: String(viewKey.scope.today.prefix(7))))
        } else if ReportInfo.find(viewKey.id).report == ReportTopic.investments {
            guard let held else { return nil }
            built = ReportMath.investmentsView(viewKey.id, held, context, today: viewKey.scope.today)
        } else {
            guard let figures = data?.forScope(viewKey.data) ?? figures[viewKey.data] else { return nil }
            if wantsPortfolio && held == nil && portfolioFailure?.scope != viewKey.data { return nil }
            built = ReportMath.reportView(viewKey.id, figures, context, viewKey.scope, viewKey.options, portfolio: held)
        }
        memo.key = viewKey
        memo.value = .some(built)
        return .some(built)
    }

    /// The view on screen, for the next time this report opens on these filters: kept for the
    /// budget it was worked out for, which the keep refuses if another has opened since.
    private func keepShown(owner: String?) {
        guard let shown else { return }
        PageKeep.shared.keep("report.view", scope: shown.scope.shows, version: shown.scope.data.version, owner: owner, shown)
    }

    private func loadContext() async {
        let version = store.version
        let budget = store.budget
        let cache = cache
        let value = await Task.detached(priority: .userInitiated) { cache.get(version: version, budget: budget) }.value
        if version == store.version { context = value }
    }

    /// A report belongs to its exact snapshot and filters; new labels must never describe old figures.
    private func loadData(_ key: ReportKey) async {
        guard !isForecast, !isInvestments, !isSheet, !isSavings, !isLiquidity, data?.scope != key, key.version == store.version, store.budget != nil else { return }
        // Figures in hand, fetched before or ahead, are shown at once.
        if let held = figures[key] {
            data = ReportScoped(scope: key, value: held)
            if failure?.scope == key { failure = nil }
            return
        }
        // Kept for the budget asked about, before anything is awaited.
        let kept = figures
        // Filters ticked in quick succession ask the engine once, for the last of them.
        if data != nil {
            try? await Task.sleep(for: .milliseconds(150))
            guard !Task.isCancelled else { return }
        }
        do {
            #if DEBUG
            // `-slowPages` makes the figures take a while, to see what waiting for them looks like.
            if PageWarm.slowForTesting { try await Task.sleep(for: .seconds(2)) }
            #endif
            let json = try await store.query("reports", key.filter)
            let parsed = await Task.detached(priority: .userInitiated) { ReportMath.parseReport(json) }.value
            guard !Task.isCancelled else { return }
            kept[key] = parsed
            data = ReportScoped(scope: key, value: parsed)
            if failure?.scope == key { failure = nil }
        } catch {
            guard !Task.isCancelled else { return }
            failure = ReportScoped(scope: key, value: error.localizedDescription)
        }
    }

    /// Whether what's on screen isn't yet these exact figures.
    private func waiting(_ key: ReportKey, viewKey: ReportViewKey) -> Bool {
        if isForecast { return forecastShown?.scope.data != forecastKey }
        if isSavings { return !savings.current && savings.error == nil }
        if isLiquidity { return !liquidity.current && liquidity.error == nil }
        return problem(key) == nil && shown?.scope != viewKey
    }

    /// Whether the figures the fetching ahead starts from are in. An Investments report's are the
    /// investments report; the Forecast, with figures of its own, has none to wait for.
    private func fetchesAhead(_ key: ReportKey) -> Bool {
        if isForecast { return true }
        if isSavings || isLiquidity { return false }
        if isSheet { return sheet?.scope == key }
        return isInvestments ? portfolio?.scope == key : data?.scope == key
    }

    /// The periods either side, fetched once these figures are in, so the arrows step without waiting.
    private func fetchAhead(_ key: ReportKey) async {
        guard fetchesAhead(key), key.version == store.version, store.budget != nil else { return }
        let today = Dates.currentMonth
        let earliest = context?.earliestMonth ?? today
        let shown = ReportRange(preset: range.preset, from: key.from, to: key.to)
        // What this view is made of: an Investments report of the investments report alone, the
        // balance sheet of the engine's balance sheet alone, Net worth (once an account has
        // holdings) of the investments report and the reports' figures, the rest of the reports'
        // figures alone.
        let investments = isInvestments
        let balance = isSheet
        let holdings = wantsPortfolio
        // The Forecast has no period to step, nor has Allocation: only their report's other
        // views are fetched for them.
        for delta in takesRange ? [-1, 1] : [] {
            guard let next = ReportMath.stepPeriod(shown, by: delta, today: today, earliest: earliest) else { continue }
            // The same request but its months, the wealth reports' accounts included: a key
            // without them is never the one asked for when the period is stepped.
            var nextKey = key
            nextKey.from = next.from
            nextKey.to = next.to
            if balance {
                guard await fetchSheet(nextKey) else { return }
            } else if !investments {
                guard await fetch(nextKey) else { return }
            }
            if holdings {
                guard await fetchPortfolio(nextKey) else { return }
            }
        }
        // The report's other views, where they ask for other figures (Spending's Over time shows
        // twelve months where its other views show one): fetched too, so the switch between
        // views has the next one's figures in hand and the page never stands empty meanwhile.
        for view in topic.views where view.id != id && view.id != "forecast" {
            let nextKey = dataKey(for: view.id)
            guard isForecast || nextKey != key, nextKey.version == key.version else { continue }
            if view.id == "balance" {
                guard await fetchSheet(nextKey) else { return }
            } else if investments {
                guard await fetchPortfolio(nextKey) else { return }
            } else {
                guard await fetch(nextKey) else { return }
            }
        }
    }

    /// One set of figures fetched ahead and kept, unless they are in hand already. False once the
    /// page has moved on and the fetching is to stop; a set that can't be had is passed over.
    private func fetch(_ key: ReportKey) async -> Bool {
        let kept = figures
        guard kept[key] == nil else { return true }
        let json = try? await store.query("reports", key.filter)
        guard !Task.isCancelled else { return false }
        guard let json else { return true }
        let parsed = await Task.detached(priority: .utility) { ReportMath.parseReport(json) }.value
        guard !Task.isCancelled else { return false }
        kept[key] = parsed
        return true
    }

    /// The same for an investments report: fetched ahead and kept, unless it is in hand already.
    /// False once the page has moved on and the fetching is to stop.
    private func fetchPortfolio(_ key: ReportKey) async -> Bool {
        guard key.wealthAccounts != [""] else { return true }
        let kept = portfolios
        guard kept[key] == nil else { return true }
        let json = try? await store.query("investmentsReport", key.portfolioFilter)
        guard !Task.isCancelled else { return false }
        guard let json else { return true }
        let parsed = await Task.detached(priority: .utility) { ReportMath.parsePortfolio(json) }.value
        guard !Task.isCancelled else { return false }
        kept[key] = parsed
        return true
    }

    /// The same for a balance sheet: fetched ahead and kept, unless it is in hand already. False
    /// once the page has moved on and the fetching is to stop.
    private func fetchSheet(_ key: ReportKey) async -> Bool {
        let kept = sheets
        guard kept[key] == nil else { return true }
        let json = try? await store.query("balanceSheet", key.filter)
        guard !Task.isCancelled else { return false }
        guard let json else { return true }
        let parsed = await Task.detached(priority: .utility) { ReportMath.parseSheet(json) }.value
        guard !Task.isCancelled else { return false }
        kept[key] = parsed
        return true
    }

    /// The strip's twelve months. It is an extra: where they can't be had, the report shows without it.
    private func loadStrip(_ key: ReportKey) async {
        guard showsStrip, strip?.scope != key, key.version == store.version, store.budget != nil else { return }
        guard let json = try? await store.query("reports", key.filter) else { return }
        let parsed = await Task.detached(priority: .userInitiated) { ReportMath.parseReport(json) }.value
        guard !Task.isCancelled else { return }
        strip = ReportScoped(scope: key, value: parsed.months)
    }

    /// The engine's investments report for these exact filters, as the forecast has its own figures.
    private func loadPortfolio(_ key: ReportKey) async {
        guard wantsPortfolio, portfolio?.scope != key, key.version == store.version, store.budget != nil else { return }
        if key.wealthAccounts == [""] {
            portfolio = ReportScoped(scope: key, value: ReportMath.parsePortfolio([:]))
            return
        }
        // In hand, fetched before or ahead: shown at once.
        if let held = portfolios[key] {
            portfolio = ReportScoped(scope: key, value: held)
            if portfolioFailure?.scope == key { portfolioFailure = nil }
            return
        }
        // Kept for the budget asked about, before anything is awaited.
        let kept = portfolios
        // Filters ticked in quick succession ask the engine once, for the last of them.
        if portfolio != nil {
            try? await Task.sleep(for: .milliseconds(150))
            guard !Task.isCancelled else { return }
        }
        do {
            let json = try await store.query("investmentsReport", key.portfolioFilter)
            let parsed = await Task.detached(priority: .userInitiated) { ReportMath.parsePortfolio(json) }.value
            guard !Task.isCancelled else { return }
            kept[key] = parsed
            portfolio = ReportScoped(scope: key, value: parsed)
            if portfolioFailure?.scope == key { portfolioFailure = nil }
        } catch {
            guard !Task.isCancelled else { return }
            portfolioFailure = ReportScoped(scope: key, value: error.localizedDescription)
        }
    }

    /// The engine's balance sheet for these exact filters.
    private func loadSheet(_ key: ReportKey) async {
        guard isSheet, sheet?.scope != key, key.version == store.version, store.budget != nil else { return }
        // In hand, fetched before or ahead: shown at once.
        if let held = sheets[key] {
            sheet = ReportScoped(scope: key, value: held)
            if sheetFailure?.scope == key { sheetFailure = nil }
            return
        }
        // Kept for the budget asked about, before anything is awaited.
        let kept = sheets
        // Filters ticked in quick succession ask the engine once, for the last of them.
        if sheet != nil {
            try? await Task.sleep(for: .milliseconds(150))
            guard !Task.isCancelled else { return }
        }
        do {
            let json = try await store.query("balanceSheet", key.filter)
            let parsed = await Task.detached(priority: .userInitiated) { ReportMath.parseSheet(json) }.value
            guard !Task.isCancelled else { return }
            kept[key] = parsed
            sheet = ReportScoped(scope: key, value: parsed)
            if sheetFailure?.scope == key { sheetFailure = nil }
        } catch {
            guard !Task.isCancelled else { return }
            sheetFailure = ReportScoped(scope: key, value: error.localizedDescription)
        }
    }

    private func buildView(_ viewKey: ReportViewKey) async {
        guard shown?.scope != viewKey, viewKey.data.version == store.version else { return }
        // Whose figures these are, before anything is awaited: another budget opened meanwhile
        // gets none of them.
        let owner = store.pageOwner
        // Worked out already as the page was drawn (its figures had just arrived): that one is shown.
        if memo.key == viewKey, let built = memo.value {
            let sameView = shown.map { $0.scope.id == viewKey.id && $0.scope.options == viewKey.options } ?? false
            withAnimation(sameView ? .smooth(duration: 0.45) : nil) {
                shown = ReportScoped(scope: viewKey, value: built)
            }
            keepShown(owner: owner)
            return
        }
        let budget = store.budget
        let cache = cache
        let held = portfolio?.forScope(viewKey.data)
        // The balance sheet is made of the engine's balance sheet alone.
        if viewKey.id == "balance" {
            guard let sheet = sheet?.forScope(viewKey.data) else { return }
            let built = await Task.detached(priority: .userInitiated) {
                ReportBody.balance(ReportMath.balanceSheetView(sheet, cache.get(version: viewKey.data.version, budget: budget),
                                                               current: String(viewKey.scope.today.prefix(7))))
            }.value
            guard !Task.isCancelled, owner == store.pageOwner else { return }
            let sameView = shown.map { $0.scope.id == viewKey.id && $0.scope.options == viewKey.options } ?? false
            withAnimation(sameView ? .smooth(duration: 0.45) : nil) {
                shown = ReportScoped(scope: viewKey, value: built)
            }
            keepShown(owner: owner)
            return
        }
        // An Investments report is made of the investments report alone.
        if ReportInfo.find(viewKey.id).report == ReportTopic.investments {
            guard let held else { return }
            let built = await Task.detached(priority: .userInitiated) {
                ReportMath.investmentsView(viewKey.id, held, cache.get(version: viewKey.data.version, budget: budget), today: viewKey.scope.today)
            }.value
            guard !Task.isCancelled, owner == store.pageOwner else { return }
            shown = ReportScoped(scope: viewKey, value: built)
            keepShown(owner: owner)
            return
        }
        guard let figures = data?.forScope(viewKey.data) else { return }
        let built = await Task.detached(priority: .userInitiated) {
            ReportMath.reportView(viewKey.id, figures, cache.get(version: viewKey.data.version, budget: budget), viewKey.scope, viewKey.options, portfolio: held)
        }.value
        guard !Task.isCancelled, owner == store.pageOwner else { return }
        // Another period of the same view moves to its figures (the ring turns, bars grow and
        // shrink, rows slide); another view or a group opened appears as it is.
        let sameView = shown.map { $0.scope.id == viewKey.id && $0.scope.options == viewKey.options } ?? false
        withAnimation(sameView ? .smooth(duration: 0.45) : nil) {
            shown = ReportScoped(scope: viewKey, value: built)
        }
        keepShown(owner: owner)
    }

    private func forecastParams(_ key: ReportForecastKey) -> JSON {
        ["today": .string(key.today), "through": .string(ReportMath.addMonths(day: key.today, key.months)), "accountIds": JSON(key.accounts)]
    }

    private func loadForecast(_ key: ReportForecastKey) async {
        guard isForecast, forecastData?.scope != key, key.version == store.version, store.budget != nil else { return }
        if let kept = forecasts[key] {
            forecastData = ReportScoped(scope: key, value: kept)
        } else {
            do {
                let json = try await store.query("forecast", forecastParams(key))
                let parsed = await Task.detached(priority: .userInitiated) { ReportMath.parseForecast(json) }.value
                guard !Task.isCancelled else { return }
                forecastData = ReportScoped(scope: key, value: parsed)
                forecasts[key] = parsed
            } catch {
                guard !Task.isCancelled else { return }
                forecastFailure = ReportScoped(scope: key, value: error.localizedDescription)
                return
            }
        }
        await forecastAhead(key)
    }

    /// The pills' other lengths, fetched and worked out once this one is in, so a tap on one has
    /// it in hand. (The engine's suggestion for everyday spending takes the length into account,
    /// so each length is its own forecast, not a part of the longest.)
    private func forecastAhead(_ key: ReportForecastKey) async {
        let cache = cache
        for months in Self.forecastLengths where months != key.months {
            var next = key
            next.months = months
            let viewKey = ReportForecastViewKey(data: next)
            guard next.version == store.version else { return }
            if forecasts[view: viewKey] != nil { continue }
            var figures = forecasts[next]
            if figures == nil {
                guard let json = try? await store.query("forecast", forecastParams(next)) else { continue }
                guard !Task.isCancelled else { return }
                let parsed = await Task.detached(priority: .utility) { ReportMath.parseForecast(json) }.value
                guard !Task.isCancelled, next.version == store.version else { return }
                forecasts[next] = parsed
                figures = parsed
            }
            guard let figures else { continue }
            let budget = store.budget
            let model = await Task.detached(priority: .utility) {
                ReportMath.forecastView(figures, cache.get(version: next.version, budget: budget), accounts: Set(next.accounts), months: next.months,
                                        start: next.today)
            }.value
            guard !Task.isCancelled, next.version == store.version else { return }
            forecasts[view: viewKey] = model
        }
    }

    /// What the Forecast assumes is kept with the budget (the engine's setForecast), so every device shows the same.
    private func setForecast(_ values: [String: JSON]) async throws {
        var action: [String: JSON] = ["type": "setForecast"]
        action.merge(values) { _, new in new }
        try await store.committingWorkflow(.object(action))
    }

    private func buildForecast(_ viewKey: ReportForecastViewKey) async {
        guard let figures = forecastData?.forScope(viewKey.data), forecastShown?.scope != viewKey, viewKey.data.version == store.version else { return }
        let budget = store.budget
        let cache = cache
        let key = viewKey.data
        let model = await Task.detached(priority: .userInitiated) {
            ReportMath.forecastView(figures, cache.get(version: key.version, budget: budget), accounts: Set(key.accounts), months: key.months,
                                    start: key.today)
        }.value
        guard !Task.isCancelled else { return }
        forecastShown = ReportScoped(scope: viewKey, value: model)
        forecasts[view: viewKey] = model
    }
}

// MARK: Sheets

/// What a report is filtered by, a row each: the accounts and, where they apply, the categories,
/// each opening the choices it always had; then Export CSV. The months are on the page itself.
private struct ReportFiltersSheet: View {
    var filters: ReportFilters
    var accountGroups: [ReportFilterGroup]
    var accountLabel: String
    /// The categories to choose from, or nil where they don't apply.
    var categoryGroups: [ReportFilterGroup]?
    var categoryLabel: String
    /// Asks for the CSV, which is made once this sheet has closed; nil for a view with none.
    var export: (() -> Void)?
    @Environment(\.dismiss) private var dismiss
    @State private var choosingAccounts = false
    @State private var choosingCategories = false

    var body: some View {
        NavigationStack {
            AppList {
                Section {
                    Button { choosingAccounts = true } label: {
                        row(String(localized: "Accounts"), accountLabel, "wallet.pass")
                    }
                    if categoryGroups != nil {
                        Button { choosingCategories = true } label: {
                            row(String(localized: "Categories"), categoryLabel, "square.grid.2x2")
                        }
                    }
                }
                if let export {
                    Section {
                        Button {
                            export()
                            dismiss()
                        } label: {
                            Label("Export CSV", systemImage: "square.and.arrow.up")
                        }
                    }
                }
            }
            .groupedList()
            .navigationTitle("Filters")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } }
            }
        }
        .sheetDetents([.medium])
        .sheet(isPresented: $choosingAccounts) {
            ReportFilterSheet(title: String(localized: "Accounts"), groups: accountGroups,
                              selected: Binding(get: { filters.accounts }, set: { filters.accounts = $0 }))
        }
        .sheet(isPresented: $choosingCategories) {
            ReportFilterSheet(title: String(localized: "Categories"), groups: categoryGroups ?? [],
                              selected: Binding(get: { filters.categories }, set: { filters.categories = $0 }))
        }
    }

    /// A filter's row: what it is, and what is chosen.
    private func row(_ title: String, _ value: String, _ icon: String) -> some View {
        HStack(spacing: 10) {
            Image(systemName: icon).foregroundStyle(Color.urAccent).frame(width: 24)
            Text(title).foregroundStyle(Color.primary)
            Spacer(minLength: 8)
            Text(value).foregroundStyle(Color.secondary).lineLimit(1)
            Image(systemName: "chevron.forward").font(.footnote.weight(.semibold)).foregroundStyle(Color.urTertiary)
        }
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}

/// The period a report covers, over the page: its name, which opens the other periods, and the
/// arrows to the one before and the one after.
private struct ReportPeriodBar: View {
    var label: String
    /// The period's first month, which says whether a new one is later or earlier.
    var at: String
    /// Whether the period steps at all: all dates has no before or after.
    var steps: Bool
    var back: (() -> Void)?
    var forward: (() -> Void)?
    var choose: () -> Void
    @Environment(\.layoutDirection) private var direction
    /// The period shown before this one.
    @State private var was: String

    init(label: String, at: String, steps: Bool, back: (() -> Void)?, forward: (() -> Void)?, choose: @escaping () -> Void) {
        self.label = label
        self.at = at
        self.steps = steps
        self.back = back
        self.forward = forward
        self.choose = choose
        _was = State(initialValue: at)
    }

    var body: some View {
        // A later period comes in from the end and an earlier one from the start, as the arrows point.
        let later = at >= was
        let shift: CGFloat = (later ? 1 : -1) * (direction == .rightToLeft ? -18 : 18)
        HStack(spacing: 4) {
            Button(action: choose) {
                HStack(spacing: 5) {
                    Text(label).font(.title3.bold()).lineLimit(1).minimumScaleFactor(0.7)
                        .id(label)
                        .transition(.asymmetric(insertion: .offset(x: shift).combined(with: .opacity), removal: .opacity.animation(.easeOut(duration: 0.08))))
                    Image(systemName: "chevron.down").font(.footnote.weight(.bold))
                }
                .foregroundStyle(Color.primary)
                .animation(.smooth(duration: 0.28), value: label)
            }
            .accessibilityHint("Chooses another period")
            Spacer(minLength: 8)
            if steps {
                Button { back?() } label: {
                    Image(systemName: "chevron.backward").font(.body.weight(.semibold)).frame(width: 36, height: 32)
                }
                .disabled(back == nil)
                .accessibilityLabel("Previous period")
                Button { forward?() } label: {
                    Image(systemName: "chevron.forward").font(.body.weight(.semibold)).frame(width: 36, height: 32)
                }
                .disabled(forward == nil)
                .accessibilityLabel("Next period")
            }
        }
        .buttonStyle(.borderless)
        .onChange(of: at) { _, now in was = now }
    }
}

/// The periods a report can cover: a month, quarter or year, which the arrows on the page step
/// through; a run of months; all dates; a month to go to; or a custom range.
private struct ReportPeriodSheet: View {
    var filters: ReportFilters
    /// The months in force, both ends known.
    var range: ReportRange
    var earliest: String
    @Environment(\.dismiss) private var dismiss
    @State private var choosingMonth = false
    @State private var choosingRange = false
    /// A month or a custom range was chosen in a sheet over this one: this one closes after it.
    @State private var chosen = false

    var body: some View {
        let today = Dates.currentMonth
        let kind = ReportMath.periodKind(range)
        // The month a new period is built around: the end of the one in force, never past this month.
        let anchor = range.to.isEmpty || range.to > today ? today : range.to
        NavigationStack {
            AppList {
                Section {
                    choice(String(localized: "Month"), on: kind == .month) { ReportMath.period(.month, containing: anchor, today: today) }
                    choice(String(localized: "Quarter"), on: kind == .quarter) { ReportMath.period(.quarter, containing: anchor, today: today) }
                    choice(String(localized: "Year"), on: kind == .year) { ReportMath.period(.year, containing: anchor, today: today) }
                } footer: {
                    Text("The arrows beside the period go to the one before and the one after.")
                }
                Section {
                    choice(String(localized: "3 months"), on: kind == .months(3)) { ReportMath.period(.months(3), containing: anchor, today: today) }
                    choice(String(localized: "6 months"), on: kind == .months(6)) { ReportMath.period(.months(6), containing: anchor, today: today) }
                    choice(String(localized: "12 months"), on: kind == .months(12)) { ReportMath.period(.months(12), containing: anchor, today: today) }
                    // Kept without months of its own: the page reads them each time it asks for figures.
                    choice(ReportRangePreset.all.label, on: kind == .all) { ReportMath.allDates }
                }
                Section {
                    Button { choosingMonth = true } label: { Label("Go to a month…", systemImage: "calendar") }
                    Button { choosingRange = true } label: { Label("Custom range…", systemImage: "calendar.badge.plus") }
                }
            }
            .groupedList()
            .navigationTitle("Period")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } }
            }
        }
        .sheetDetents([.medium, .large])
        .sheet(isPresented: $choosingMonth, onDismiss: closeIfChosen) {
            // The month chosen: the quarter or year it is in, or the run of months ending with it, keeping the period's length.
            MonthPickerSheet(month: anchor) { month in
                filters.range = ReportMath.periodAt(range, month: month, today: today)
                chosen = true
                choosingMonth = false
            }
        }
        .sheet(isPresented: $choosingRange, onDismiss: closeIfChosen) {
            ReportRangeSheet(range: range, earliest: earliest) {
                filters.range = $0
                chosen = true
            }
        }
    }

    private func closeIfChosen() {
        if chosen { dismiss() }
    }

    /// A period to choose, marked when it is the one in force.
    private func choice(_ title: String, on: Bool, _ make: @escaping () -> ReportRange) -> some View {
        Button {
            filters.range = make()
            dismiss()
        } label: {
            HStack {
                Text(title).foregroundStyle(Color.primary)
                Spacer(minLength: 8)
                if on { Image(systemName: "checkmark").font(.body.weight(.semibold)).foregroundStyle(Color.urAccent) }
            }
            .contentShape(Rectangle())
        }
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// A custom range of whole months; the other periods are in the period's sheet.
private struct ReportRangeSheet: View {
    var onApply: (ReportRange) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var from: String
    @State private var to: String

    init(range: ReportRange, earliest: String, onApply: @escaping (ReportRange) -> Void) {
        self.onApply = onApply
        _from = State(initialValue: range.from.isEmpty ? earliest : range.from)
        _to = State(initialValue: range.to.isEmpty ? Dates.currentMonth : range.to)
    }

    var body: some View {
        NavigationStack {
            CompactForm {
                Section {
                    // From on or before To (Request 65): picking one past the other swapped them.
                    MonthRow(title: String(localized: "From"), month: $from, limits: MonthLimits(latest: to))
                    MonthRow(title: String(localized: "To"), month: $to, limits: MonthLimits(earliest: from))
                } footer: {
                    Text("Reports cover whole months, from the start of the first to the end of the last.")
                }
            }
            .navigationTitle("Custom range")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Apply") {
                        onApply(ReportMath.customRange(from: from, to: to))
                        dismiss()
                    }
                }
            }
        }
        .sheetDetents([.medium])
    }
}

/// A grouped checklist: an empty selection means all, the empty id alone means none.
private struct ReportFilterSheet: View {
    var title: String
    var groups: [ReportFilterGroup]
    @Binding var selected: Set<String>
    @Environment(\.dismiss) private var dismiss
    @State private var query = ""

    var body: some View {
        let text = query.trimmingCharacters(in: .whitespaces)
        let shownGroups = text.isEmpty ? groups : groups.map { group in
            ReportFilterGroup(name: group.name, items: group.items.filter { $0.label.localizedCaseInsensitiveContains(text) }, key: group.key)
        }.filter { !$0.items.isEmpty }
        NavigationStack {
            AppList {
                ForEach(shownGroups) { group in
                    let ids = group.items.map(\.id)
                    let every = ids.allSatisfy { ReportMath.filterIsOn(selected, $0) }
                    Section {
                        ForEach(group.items) { item in
                            let on = ReportMath.filterIsOn(selected, item.id)
                            Button {
                                selected = ReportMath.filterToggle(groups, selected, [item.id], on: !on)
                            } label: {
                                HStack {
                                    Text(item.label).foregroundStyle(Color.primary)
                                    Spacer()
                                    Image(systemName: on ? "checkmark.circle.fill" : "circle")
                                        .foregroundStyle(on ? Color.urAccent : Color.secondary)
                                        .imageScale(.large)
                                }
                            }
                            .accessibilityAddTraits(on ? .isSelected : [])
                        }
                    } header: {
                        HStack {
                            Text(group.name)
                            Spacer()
                            Button(every ? "Deselect all" : "Select all") {
                                selected = ReportMath.filterToggle(groups, selected, ids, on: !every)
                            }
                            .font(.footnote.weight(.semibold))
                            .accessibilityLabel(every ? "Deselect all in \(group.name)" : "Select all in \(group.name)")
                        }
                        .textCase(nil)
                    }
                }
                if shownGroups.isEmpty {
                    if text.isEmpty {
                        ContentUnavailableView("Nothing to choose", systemImage: "line.3.horizontal.decrease.circle")
                    } else {
                        ContentUnavailableView.search(text: text)
                    }
                }
            }
            .groupedList()
            .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: "Search \(title.lowercased())")
            .navigationTitle(title)
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } }
                ToolbarItemGroup(placement: .bottomBarItems) {
                    Button("Select all") { selected = [] }.disabled(selected.isEmpty)
                    Spacer()
                    Button("Select none") { selected = [""] }.disabled(selected == [""])
                }
            }
        }
    }
}

/// The everyday spending a forecast assumes, typed in; left empty, the suggestion.
private struct ReportEverydaySheet: View {
    var current: Int64
    var onSave: (Int64?) async throws -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var text: String
    @State private var error: String?

    init(current: Int64, onSave: @escaping (Int64?) async throws -> Void) {
        self.current = current
        self.onSave = onSave
        _text = State(initialValue: Money.editable(current))
    }

    var body: some View {
        NavigationStack {
            CompactForm {
                Section {
                    AmountField(title: String(localized: "Monthly Everyday Spending"), text: $text)
                    FormErrorView(message: error)
                } footer: {
                    Text("Spending that isn't scheduled, spread evenly over each day. Leave it empty to use the suggestion.")
                }
            }
            .navigationTitle("Everyday spending")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        Task {
                            do {
                                let blank = text.trimmingCharacters(in: .whitespaces).isEmpty
                                let amount: Int64? = blank ? nil : abs(try Money.parse(text))
                                if amount != current { try await onSave(amount) }
                                dismiss()
                            } catch {
                                self.error = error.localizedDescription
                            }
                        }
                    }
                }
            }
        }
        .sheetDetents([.medium])
    }
}

/// The income a forecast assumes each month, kept as the budget's expected income (left empty, it
/// goes by what came in lately), and the day it comes, or spread over the month.
private struct ReportIncomeSheet: View {
    /// The budget's expected income, nil while it goes by what came in, and the payday shown
    /// (typed or learned; 0 spread over the month). Only what's changed is saved, so a learned
    /// payday stays learned.
    var expected: Int64?
    var shownPayday: Int
    var onSave: ([String: JSON]) async throws -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var text: String
    @State private var payday: Int
    @State private var error: String?

    init(expected: Int64?, payday: Int, onSave: @escaping ([String: JSON]) async throws -> Void) {
        self.expected = expected
        self.shownPayday = payday
        self.onSave = onSave
        _text = State(initialValue: expected.map { Money.editable($0) } ?? "")
        _payday = State(initialValue: payday)
    }

    var body: some View {
        NavigationStack {
            CompactForm {
                Section {
                    AmountField(title: String(localized: "Expected Monthly Income"), text: $text)
                    Picker("Payday", selection: $payday) {
                        Text("Spread over the month").tag(0)
                        ForEach(1...31, id: \.self) { Text(verbatim: Dates.ordinal($0)).tag($0) }
                    }
                    FormErrorView(message: error)
                } footer: {
                    Text("The income you expect each month. Leave it empty to go by what came in lately.")
                }
            }
            .navigationTitle("Income")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        Task {
                            do {
                                let blank = text.trimmingCharacters(in: .whitespaces).isEmpty
                                let amount = blank ? nil : abs(try Money.parse(text))
                                var changes: [String: JSON] = [:]
                                if amount != expected { changes["expectedIncome"] = amount.map(JSON.int) ?? .null }
                                if payday != shownPayday { changes["payday"] = .int(Int64(payday)) }
                                if !changes.isEmpty { try await onSave(changes) }
                                dismiss()
                            } catch {
                                self.error = error.localizedDescription
                            }
                        }
                    }
                }
            }
        }
        .sheetDetents([.medium])
    }
}

// MARK: The transactions behind a figure

/// The transactions behind a report figure, newest first; one opens in the editor, or all of
/// them in the register. A category with subcategories lists its spending by them above the lines
/// (spending::breakdown); picking a row narrows the lines, the figures, the register and the export
/// to it. The choice is this page's, so Back from the register or the editor finds it as it was,
/// worked out again from the budget as it is.
private struct ReportDrillView: View {
    @Environment(BudgetStore.self) private var store
    var request: ReportDrillRequest
    var cache: ReportBudgetCache
    /// The transactions, kept per request, so going back to a figure opens on them.
    @State private var model = Loaded<ReportDrillModel>()
    /// Counts the times the transactions are asked for again (Try again).
    @State private var attempt = 0
    @State private var editing: TransactionEditorRequest?
    @State private var search = ""
    /// A category's subcategory choice, and its rows (for the whole category, whatever is chosen).
    @State private var choice: SubcategoryChoice
    @State private var rows = Loaded<ReportSubcategoryRows>()
    @State private var rowsAttempt = 0
    @State private var exportFile: TextFile?
    @State private var exporting = false
    @State private var exportError: String?
    /// Asks before the file leaves while amounts are hidden, as the report's own CSV does (F16).
    @State private var realValues: RealValuesRequest?
    private var error: String? { model.error }

    init(request: ReportDrillRequest, cache: ReportBudgetCache) {
        self.request = request
        self.cache = cache
        _choice = State(initialValue: request.target.subcategory)
    }

    /// The category whose lines can be told apart by subcategory, when this is a category's drill.
    private var parent: String? {
        request.target.dimension == "category" && request.target.key != ReportMath.uncategorized ? request.target.key : nil
    }
    private var children: SubcategoryIndex { SubcategoryIndex(budget: store.budget ?? .null) }
    /// The choice while it still holds: a child deleted or moved since falls back to the whole category.
    private var chosen: SubcategoryChoice { parent.map { choice.current(in: children, parent: $0) } ?? .all }

    var body: some View {
        let detail = parent.map { SubcategoryChoice.has(children, parent: $0) } ?? false
        let chosen = chosen
        let drill = model.value
        let query = search.trimmingCharacters(in: .whitespaces)
        let lines = (drill?.lines ?? []).filter {
            query.isEmpty || $0.payee.localizedCaseInsensitiveContains(query) || $0.detail.localizedCaseInsensitiveContains(query)
                || $0.amount.contains(query)
        }
        AppList {
            Section {
                if let drill { Text(drill.range).font(.subheadline).foregroundStyle(Color.secondary) }
                ViewThatFits(in: .horizontal) {
                    HStack(alignment: .top) { figures(drill) }
                    VStack(alignment: .leading, spacing: 10) { figures(drill, stacked: true) }
                }
                .padding(.vertical, 4)
                if let register = registerTarget {
                    // By its destination: a report's stack has no path for registers of its own.
                    NavigationLink { TransactionsList(target: register) } label: { Label("Open in register", systemImage: "list.bullet.rectangle") }
                }
                if detail, rows.value?.rows.isEmpty == false {
                    Button { export(chosen) } label: { Label("Export CSV", systemImage: "square.and.arrow.up") }
                    if let exportError { FormErrorView(message: exportError) }
                }
            }
            if detail { subcategorySection(chosen) }
            if let error {
                Section {
                    FormErrorView(message: error)
                    Button("Try again") { attempt += 1 }
                }
            }
            if let drill {
                Section {
                    if drill.lines.isEmpty {
                        Text("No transactions.").foregroundStyle(Color.secondary)
                    } else if lines.isEmpty {
                        ContentUnavailableView.search(text: query)
                    }
                    ForEach(lines) { line in
                        Button { open(line, drill) } label: { row(line) }
                    }
                }
                .heldStill(model.held)
            }
        }
        .groupedList()
        .pageProgress(model)
        .searchable(text: $search, prompt: "Search these transactions")
        .navigationTitle(request.target.title)
        .inlineTitle()
        .cover(item: $editing) { TransactionEditor(request: $0) }
        .loadPage("report.drill", scope: ReportDrillScope(request: request, choice: chosen), version: store.version, attempt: attempt,
                  into: $model) { try await load(chosen) }
        .loadPage("report.subcategories", scope: request, version: store.version, attempt: rowsAttempt, into: $rows) { try await loadRows() }
        .realValuesConfirmation($realValues)
        .fileExporter(isPresented: $exporting, document: exportFile, contentType: .commaSeparatedText,
                      defaultFilename: "urbudget-subcategories-\(request.from)-\(request.to).csv") { result in
            // A file that couldn't be saved says why, as the report's own export does.
            if case .failure(let error) = result { exportError = error.localizedDescription }
        }
    }

    /// The choice of lines over them, chosen like tabs: All transactions, each child (archived ones
    /// marked), then No subcategory, each with what it spent.
    @ViewBuilder private func subcategorySection(_ chosen: SubcategoryChoice) -> some View {
        Section {
            if let failed = rows.error, rows.value == nil {
                FormErrorView(message: failed)
                Button("Try again") { rowsAttempt += 1 }
            } else if let list = rows.value {
                ChipRow(shows: AnyHashable(chosen)) {
                    ChoiceChip(label: String(localized: "All transactions"), figure: list.total, on: chosen == .all) { choice = .all }.id(AnyHashable(SubcategoryChoice.all))
                    ForEach(list.rows) { row in
                        ChoiceChip(label: row.archived ? "\(row.name) · \(String(localized: "Archived"))" : row.name, figure: row.amount,
                                   on: chosen == row.choice) { choice = row.choice }
                            .id(AnyHashable(row.choice))
                    }
                }
                .padding(.vertical, 2)
                .listRowBackground(Color.clear)
                .listRowSeparator(.hidden)
                .accessibilityElement(children: .contain)
                .accessibilityLabel(Text("Subcategories"))
            } else if rows.slow {
                // Once the rows are slow to come, a row says so; quick work shows nothing, so the lines don't jump.
                ProgressRow(text: nil)
            }
        }
        .heldStill(rows.held)
    }

    private func loadRows() async throws -> ReportSubcategoryRows {
        guard let parent, let budget = store.budget, SubcategoryChoice.has(children, parent: parent) else { return ReportSubcategoryRows(total: "", rows: []) }
        let version = store.version
        let cache = cache
        let json = try await store.query("subcategoryBreakdown", ReportMath.subcategoryRequest(
            from: request.from, to: request.to, accounts: request.accounts, categories: request.categories, parent: parent))
        return await Task.detached(priority: .userInitiated) { ReportMath.subcategoryRows(json, cache.get(version: version, budget: budget)) }.value
    }

    /// The engine writes the chosen rows by month, then the system asks where to save them; while
    /// amounts are hidden, the file's real figures are asked about first (plan 8.7).
    private func export(_ chosen: SubcategoryChoice) {
        guard let parent else { return }
        exportError = nil
        Task {
            do {
                let json = try await store.query("subcategoryCsv", ReportMath.subcategoryRequest(
                    from: request.from, to: request.to, accounts: request.accounts, categories: request.categories, parent: parent, choice: chosen))
                exportFile = TextFile(data: Data(json.string.utf8))
                RealValuesRequest.ask(.export, into: $realValues) { exporting = true }
            } catch {
                // In the engine's words, as the report's own export says it.
                exportError = error.localizedDescription
            }
        }
    }

    /// Where the register shows the figure's transactions (Android's registerTarget): its category
    /// or payee over the report's months, or the day, in the one account the report is filtered
    /// to. Income sources have no register filter.
    private var registerTarget: RegisterTarget? {
        let target = request.target
        let from = target.from ?? ReportMath.firstDay(request.from)
        let through = target.to ?? ReportMath.lastDay(request.to)
        let account = request.accounts.count == 1 ? request.accounts[0] : ""
        switch target.dimension {
        case "category":
            return RegisterTarget(category: target.key == ReportMath.uncategorized ? NeedsCategory : target.key, account: account, from: from, through: through,
                                  subcategory: target.key == ReportMath.uncategorized ? "" : chosen.key)
        case "payee":
            return target.key.isEmpty ? nil : RegisterTarget(account: account, from: from, through: through, search: target.key)
        case "day":
            return RegisterTarget(account: account, from: from, through: through)
        default:
            return nil
        }
    }

    /// `stacked`: one under another, every figure starts at the edge, Average too (A6-F97).
    @ViewBuilder private func figures(_ drill: ReportDrillModel?, stacked: Bool = false) -> some View {
        let income = request.target.dimension == "income"
        Figure(label: drill?.figureLabel ?? (income ? String(localized: "Received") : String(localized: "Spent")), value: drill?.figure ?? "—")
        if !stacked { Spacer(minLength: 12) }
        Figure(label: String(localized: "Transactions"), value: drill?.count ?? "—")
        if !stacked { Spacer(minLength: 12) }
        Figure(label: String(localized: "Average"), value: drill?.average ?? "—", alignment: stacked ? .leading : .trailing)
    }

    private func row(_ line: ReportDrillLine) -> some View {
        HStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 2) {
                Text(line.payee).lineLimit(1)
                Text(amounts: line.detail).font(.footnote).foregroundStyle(Color.secondary).lineLimit(2)
            }
            Spacer(minLength: 10)
            Text(amounts: line.amount).fontWeight(.semibold).monospacedDigit().lineLimit(1)
                .foregroundStyle(line.positive ? Color.urPositive : Color.primary)
        }
        .foregroundStyle(Color.primary)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
        .accessibilityHint("Opens the transaction")
    }

    /// The saved record as it is now, else as it was when the figures were worked out.
    private func open(_ line: ReportDrillLine, _ drill: ReportDrillModel) {
        if let record = store.budget?.row("transactions", id: line.transactionId) ?? drill.records[line.transactionId] {
            editing = TransactionEditorRequest(transaction: record)
        }
    }

    /// The engine's lines and figures for the figure, narrowed to the category's choice of lines.
    private func load(_ choice: SubcategoryChoice) async throws -> ReportDrillModel {
        let version = store.version
        guard let budget = store.budget else { throw CancellationError() }
        let request = request
        let cache = cache
        let json = try await store.query("reportDrill", ReportMath.drillRequest(request.params, choice: parent == nil ? .all : choice))
        return await Task.detached(priority: .userInitiated) {
            ReportMath.drill(json, budget, cache.get(version: version, budget: budget), income: request.target.dimension == "income",
                             from: request.target.from ?? ReportMath.firstDay(request.from),
                             to: request.target.to ?? ReportMath.lastDay(request.to), accounts: Set(request.accounts))
        }.value
    }
}

/// A drill's lines are kept per figure and choice of a category's lines.
private struct ReportDrillScope: Hashable {
    var request: ReportDrillRequest
    var choice: SubcategoryChoice
}
