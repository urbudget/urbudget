import SwiftUI

/// The engine's reading of what the budget's money can do today (`liquidityReport`), in the shape
/// its row and its page draw.
struct LiquidityModel: Equatable, Sendable {
    struct Category: Identifiable, Equatable, Sendable {
        /// Its name and what it can spend now, over what it has and what of that is locked.
        var row: ReportFigureRow
        /// "120.00 short of what's locked", when the category has less than it has locked.
        var gap: String?
        var id: String { row.key }
    }
    var locked: String
    /// "Cash could run 500.00 short from 3 Mar": what's scheduled alone can't be paid, or can't
    /// with usual spending added.
    var warning: String?
    var tiles: [ReportTile]
    var chart: ReportLinesModel?
    var legend: [ReportLegendItem]
    var title: String
    /// Why the forecast doesn't cover everything.
    var incomplete: String?
    var categories: [Category]

    init(_ r: JSON, currency: String) {
        func amount(_ value: Int64) -> String { money(value, currency) }
        locked = amount(r.long("locked"))
        let gap = r["gap"]
        if gap.isObject {
            let short = amount(gap.long("amount")), day = Money.date(gap.text("date"))
            warning = String(localized: "Cash could run \(short) short from \(day)")
        }
        let loose = amount(r.long("unlinked"))
        tiles = [
            ReportTile(label: String(localized: "Accessible cash"), value: amount(r.long("liquid")), note: String(localized: "Checking, savings and cash accounts")),
            ReportTile(label: String(localized: "Locked in certificates"), value: locked, note: r.long("unlinked") != 0 ? String(localized: "\(loose) not linked") : nil),
        ]
        let lowest = r["lowest"]
        if lowest.isObject {
            tiles.append(ReportTile(label: String(localized: "Lowest Balance"), value: amount(lowest.long("amount")),
                                    note: lowest.text("date") == r.text("today") ? String(localized: "today") : Money.date(lowest.text("date")),
                                    tone: lowest.long("amount") < 0 ? .negative : .none))
        }
        if !r["nextMaturity"].isNull, let from = Dates.day(r.text("today")), let to = Dates.day(r.text("nextMaturity")) {
            let left = Deposits.days(Int64((to.timeIntervalSince(from) / 86_400).rounded()))
            tiles.append(ReportTile(label: String(localized: "Next maturity"), value: Money.date(r.text("nextMaturity")),
                                    note: [r.text("nextName"), left].filter { !$0.isEmpty }.joined(separator: " · ")))
        }
        let day = Money.date(r.text("through"))
        title = String(localized: "Cash through \(day)")
        // A balance a day from today, as the forecast draws its own.
        let days = r["line"].array.isEmpty ? [] : Array(ReportMath.days(from: r.text("today"), through: r.text("through"), limit: 2000))
        func line(_ key: String) -> [Double?] { r[key].array.prefix(days.count).map { Double($0.int) } }
        let lines = [
            ReportLineSeries(key: "forecast", label: String(localized: "Forecast"), color: 0, values: line("line")),
            ReportLineSeries(key: "known", label: String(localized: "Known Transactions Only"), color: 1, values: line("known"), dashed: true),
        ]
        let today = String(localized: "Today")
        chart = days.isEmpty ? nil : ReportMath.linesModel(
            label: title, keys: days, series: lines, format: { amount(ReportMath.jround($0)) },
            axis: { ReportMath.compactMoney($0) }, unit: HoldingsPage.axisUnit(currency),
            xTick: { day, index in index == 0 ? ReportMath.plainTick(today) : day.hasSuffix("-01") ? ReportMath.plainTick(ReportMath.monthAbbrev(day)) : nil },
            title: { Money.date($0) })
        legend = lines.map { ReportLegendItem(label: $0.label, color: $0.color, line: true, dashed: $0.dashed) }
        incomplete = r.flag("incomplete") ? (r.text("forecastError").isEmpty ? String(localized: "Forecast incomplete") : r.text("forecastError")) : nil
        categories = r.rows("categories").map { category in
            let gap = amount(category.long("fundingGap")), locked = amount(category.long("locked"))
            return Category(row: ReportFigureRow(key: category.text("categoryId"), title: category.text("name"), value: amount(category.long("accessible")),
                                                 subtitle: "\(String(localized: "Available")) \(amount(category.long("available"))) · \(String(localized: "\(locked) locked"))"),
                            gap: category.long("fundingGap") > 0 ? String(localized: "\(gap) short of what's locked") : nil)
        }
    }

    /// Today's, for the whole budget, whatever month is being edited or a report is filtered to.
    @MainActor static func load(_ store: BudgetStore) async throws -> LiquidityModel {
        let currency = store.currency
        let read = try await store.query("liquidityReport", ["today": .string(Dates.today)])
        guard read.isObject else { throw CancellationError() }
        return LiquidityModel(read, currency: currency)
    }
}

/// Whether certificates back the budget, so part of its money is locked.
extension JSON {
    var backsBudget: Bool { rows("accounts").contains { $0.text("accountType") == "termDeposit" && AccountTypes.onBudget($0) } }
}

/// Under Unassigned while certificates back the budget: how much of its money is locked, and, as
/// the page's other warnings, that cash runs short before a certificate matures. Opens the rest.
struct LiquidityRow: View {
    @Environment(BudgetStore.self) private var store
    @State private var page = Loaded<LiquidityModel>()
    @State private var open = false

    var body: some View {
        Group {
            Button { open = true } label: {
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 8) {
                        label
                        Spacer(minLength: 8)
                        figure
                        chevron
                    }
                    HStack(spacing: 8) {
                        VStack(alignment: .leading, spacing: 2) {
                            label
                            figure
                        }
                        Spacer(minLength: 8)
                        chevron
                    }
                }
                .foregroundStyle(Color.primary)
                .padding(.horizontal, 18)
                .padding(.vertical, 12)
                .background(Color.cardBackground, in: RoundedRectangle(cornerRadius: 18, style: .continuous))
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityElement(children: .combine)
            .accessibilityHint(Text("Liquidity"))
            // On the row alone: on the group they would be the warning's too.
            .loadPage("budget.liquidity", version: DayVersion(store.version), into: $page) { try await LiquidityModel.load(store) }
            .sheet(isPresented: $open) { LiquidityPage() }
            if let warning = page.value?.warning {
                Notice(text: warning, icon: "exclamationmark.triangle.fill", action: String(localized: "Show")) { open = true }
            }
        }
    }

    private var label: some View { Text("Locked in certificates").font(.subheadline) }
    private var chevron: some View { Image(systemName: "chevron.forward").font(.footnote.weight(.semibold)).foregroundStyle(Color.secondary).accessibilityHidden(true) }
    private var figure: some View {
        Text(amounts: page.value?.locked ?? "—").font(.subheadline.weight(.semibold)).monospacedDigit().lineLimit(1).contentTransition(.numericText())
    }
}

/// Savings & Deposits' Liquidity over the budget, from the row there.
struct LiquidityPage: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var page = Loaded<LiquidityModel>()
    @State private var attempt = 0

    var body: some View {
        NavigationStack {
            AppList {
                if let problem = page.error {
                    Section {
                        Notice(text: problem, tone: "negative", icon: "exclamationmark.triangle.fill", action: String(localized: "Try again")) { attempt += 1 }
                            .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
                    }
                }
                if let model = page.value { LiquidityBody(model: model) }
            }
            .groupedList()
            .pageProgress(page)
            .navigationTitle("Liquidity")
            .inlineTitle()
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
        }
        .loadPage("budget.liquidity", version: DayVersion(store.version), attempt: attempt, into: $page) { try await LiquidityModel.load(store) }
    }
}

/// Savings & Deposits › Liquidity: what the whole budget can spend today and what's locked, where
/// its cash is heading meanwhile (drawn as the forecast is), and the categories whose money is in
/// certificates.
struct LiquidityBody: View {
    var model: LiquidityModel
    @State private var pin: String?

    var body: some View {
        if let warning = model.warning {
            Section {
                Notice(text: warning, icon: "exclamationmark.triangle.fill").listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
            }
        }
        ReportTilesSection(tiles: model.tiles)
        if let chart = model.chart {
            let pin = Binding(get: { ReportMath.validPin(self.pin, in: chart.keys) }, set: { self.pin = $0 })
            Section {
                VStack(alignment: .leading, spacing: 10) {
                    ReportLinesChart(model: chart, legend: model.legend, height: 260, pin: pin)
                    PointStepper(keys: chart.keys, titles: chart.titles, pin: pin, days: true)
                }
                .padding(.vertical, 6)
            } header: {
                ReportSectionHeader(title: model.title)
            } footer: {
                if let incomplete = model.incomplete { Text(incomplete) }
            }
        } else if let incomplete = model.incomplete {
            Section { Text(incomplete).font(.footnote).foregroundStyle(Color.secondary) }
        }
        if !model.categories.isEmpty {
            Section {
                ForEach(model.categories) { category in
                    VStack(alignment: .leading, spacing: 2) {
                        ReportFigureRowView(row: category.row)
                        if let gap = category.gap { Text(amounts: gap).font(.footnote).foregroundStyle(Color.urWarning) }
                    }
                    .accessibilityElement(children: .combine)
                }
            } header: {
                ReportSectionHeader(title: String(localized: "Categories with locked money"), aside: String(localized: "Can spend now"))
            }
        }
    }
}
