import SwiftUI

/// Savings and certificates together (`savingsReport`): what there is today, how it grew, what it
/// earned and what's coming, written out for the report's body.
struct SavingsReportModel: Equatable, Sendable {
    struct Account: Identifiable, Equatable, Sendable {
        var id: String
        var name: String
        var figure: String
        /// "4.20% · Interest 120.00 · 3.10% yield"; empty for one that earns nothing.
        var detail: String
    }
    struct Certificate: Identifiable, Equatable, Sendable {
        var id: String
        var account: String
        var name: String
        var figure: String
        /// "First National · 4.50% · Expected profit 451.23".
        var detail: String
        /// "Matures 03/02/2027", and "40 days left".
        var maturity: String
        var standing: String
        var due: Bool
        var soon: Bool
        var share: Double
    }
    let balancesOnly: Bool
    var tiles: [ReportTile]
    var balance: ReportColumnModel
    var balanceLegend: [ReportLegendItem]?
    var earnings: ReportColumnModel?
    var earningsLegend: [ReportLegendItem]?
    var accounts: [Account]
    /// What the savings accounts hold and earned together, with more than one.
    var savings: ReportFigureRow?
    var certificates: [Certificate]
    var locked: String
    var goals: [JSON]
    var estimates: [ReportFigureRow]
    var projected: String
    var incomplete: Bool
    var empty: Bool

    init(_ r: JSON, currency: String, names: [String: String]) {
        func amount(_ value: Int64) -> String { money(value, currency) }
        func signed(_ value: Int64) -> String { Investments.signed(value, currency) }
        let balancesOnly = r.flag("balancesOnly")
        self.balancesOnly = balancesOnly
        let combined = r["combined"], deposits = r["deposits"], totals = r["savings"]
        let banks = deposits.rows("allocation"), kept = r.rows("accounts"), months = r.rows("months")
        let from = r.text("from"), to = r.text("to")
        let span = from == to ? Dates.shortMonthLabel(from) : "\(Dates.shortMonthLabel(from)) – \(Dates.shortMonthLabel(to))"
        let both = !kept.isEmpty && !banks.isEmpty
        empty = kept.isEmpty && banks.isEmpty

        tiles = [ReportTile(label: String(localized: "Total balance"), value: amount(combined.long("balance")), note: String(localized: "Today"))]
        if both {
            tiles.append(ReportTile(label: String(localized: "Savings"), value: amount(combined.long("liquid")), note: String(localized: "On budget")))
            let loose = amount(combined.long("unallocated")), inside = amount(combined.long("onBudgetPrincipal"))
            tiles.append(ReportTile(
                label: String(localized: "Term deposits"), value: amount(combined.long("depositBalance")),
                note: combined.long("unallocated") != 0 ? String(localized: "\(loose) isn't in a certificate")
                    : combined.long("onBudgetPrincipal") == 0 ? String(localized: "Off budget")
                    : combined.long("offBudgetPrincipal") == 0 ? String(localized: "On budget") : String(localized: "\(inside) on budget")))
        }
        let earned = combined.long("netEarnings"), growth = combined.long("growth")
        if !balancesOnly {
            tiles.append(ReportTile(label: String(localized: "Net earnings"), value: signed(earned), note: span, tone: HoldingsPage.tone(earned)))
        }
        tiles.append(ReportTile(label: String(localized: "Change"), value: signed(growth), note: span, tone: HoldingsPage.tone(growth)))

        /// Savings and certificates as one stack a month, each where there is any.
        func columns(_ label: String, _ series: [(key: String, label: String, color: Int, field: String, shown: Bool)]) -> (ReportColumnModel, [ReportLegendItem]?) {
            let drawn = series.filter(\.shown).map { item in
                ReportColumnSeries(key: item.key, label: item.label, color: item.color, values: months.map { Double($0.long(item.field)) })
            }
            let model = ReportMath.columnModel(label: label, keys: months.map { $0.text("month") }, series: drawn, format: { amount(ReportMath.jround($0)) },
                                               axis: { ReportMath.compactMoney($0) }, unit: HoldingsPage.axisUnit(currency))
            return (model, drawn.count > 1 ? drawn.map { ReportLegendItem(label: $0.label, color: $0.color) } : nil)
        }
        // Two series take the first two colours; one alone takes the first, as every chart's does.
        let deposited = kept.isEmpty ? 0 : 1
        (balance, balanceLegend) = columns(String(localized: "Balance by Month"), [
            ("savings", String(localized: "Savings"), 0, "liquid", !kept.isEmpty), ("deposits", String(localized: "Term deposits"), deposited, "locked", !banks.isEmpty),
        ])
        if !balancesOnly, months.contains(where: { $0.long("netEarnings") != 0 }) {
            (earnings, earningsLegend) = columns(String(localized: "Earnings by Month"), [
                ("interest", Deposits.interest, 0, "interest", !kept.isEmpty), ("profit", String(localized: "Deposit profit"), deposited, "depositGain", !banks.isEmpty),
            ])
        }

        accounts = kept.map { account in
            if balancesOnly {
                var detail = String(localized: "Change") + " " + signed(account.long("growth"))
                if account.flag("archived") { detail += " · " + String(localized: "closed") }
                return Account(id: account.text("accountId"), name: account.text("name"), figure: amount(account.long("balance")), detail: detail)
            }
            let yield = account["yieldPercent"].isNull ? nil : Deposits.yield(account["yieldPercent"])
            // An account with no rate that has earned nothing has nothing to say about interest.
            let earns = account["current"].isObject || account.long("earned") != 0
            let parts = [account["current"].isObject ? Deposits.savingsRate(account["current"].long("ratePpm")) : nil,
                         earns ? "\(Deposits.interest) \(amount(account.long("earned")))" : nil,
                         earns ? yield.map { String(localized: "\($0) yield") } : nil,
                         account.flag("archived") ? String(localized: "closed") : nil]
            return Account(id: account.text("accountId"), name: account.text("name"), figure: amount(account.long("balance")), detail: parts.compactMap { $0 }.joined(separator: " · "))
        }
        savings = kept.count > 1 ? ReportFigureRow(key: "total", title: String(localized: "Total"), value: amount(totals.long("balance")),
                                                   subtitle: balancesOnly ? nil : "\(Deposits.interest) \(amount(totals.long("earned")))", style: .total) : nil
        certificates = Deposits.active(deposits).sorted { $0.text("maturity") < $1.text("maturity") }.map { c in
            let profit = amount(c.long("estimatedProfit"))
            return Certificate(
                id: c.text("id"), account: c.text("accountId"), name: c.text("name"), figure: amount(c.long("outstanding")),
                detail: [c.text("bank"), c.long("rate") > 0 ? Deposits.certificateRate(c.long("rate")) : "",
                         c["estimatedProfit"].isNull ? "" : String(localized: "Expected profit \(profit)")].filter { !$0.isEmpty }.joined(separator: " · "),
                maturity: Deposits.ends(c), standing: Deposits.standing(c),
                due: c["next"].flag("due"), soon: c["next"].flag("soon") && c["next"].flag("maturity"), share: Double(c.long("progress")) / 100)
        }
        locked = amount(deposits["totals"].long("principal"))
        goals = r.rows("goals")
        estimates = r.rows("estimates").prefix(6).enumerated().map { index, row in
            ReportFigureRow(key: "estimate:\(index)", title: Money.date(row.text("date")), value: amount(row.long("amount")), subtitle: names[row.text("accountId")])
        }
        projected = amount(combined.long("projectedInterest"))
        incomplete = r.flag("incomplete")
    }

    /// The report for these months and accounts, as a report's request writes them.
    @MainActor static func load(_ store: BudgetStore, _ filter: JSON) async throws -> SavingsReportModel {
        let currency = store.currency
        let names = Dictionary((store.budget?.rows("accounts") ?? []).map { ($0.text("id"), $0.text("name")) }, uniquingKeysWith: { first, _ in first })
        let read = try await store.query("savingsReport", filter)
        guard read.isObject else { throw CancellationError() }
        return await Task.detached(priority: .userInitiated) { SavingsReportModel(read, currency: currency, names: names) }.value
    }

    /// The accounts to choose from: savings, then certificates, then the closed ones.
    static func filterGroups(_ budget: JSON?) -> [ReportFilterGroup] {
        let accounts = (budget?.rows("accounts") ?? []).filter(\.keepsDeposits)
        let open = accounts.filter { !$0.flag("archived") }
        return [
            (String(localized: "Savings"), open.filter(\.isSavingsAccount)), (String(localized: "Term deposits"), open.filter { !$0.isSavingsAccount }),
            (String(localized: "Closed"), accounts.filter { $0.flag("archived") }),
        ].filter { !$0.1.isEmpty }.map { group in
            ReportFilterGroup(name: group.0, items: group.1.map { ReportFilterItem(id: $0.text("id"), label: $0.text("name")) })
        }
    }

    /// Whether the budget has an account this report is about.
    static func has(_ budget: JSON?) -> Bool { budget?.rows("accounts").contains(where: \.keepsDeposits) == true }

    /// The overview's card: what savings and certificates came to by month, and what they earned.
    static func card(_ r: JSON, currency: String, current: String?) -> ReportOverviewCard? {
        let months = r.rows("months")
        guard let last = months.last, !r.rows("accounts").isEmpty || !r["deposits"].rows("allocation").isEmpty else { return nil }
        let keys = months.map { $0.text("month") }, values = months.map { $0.long("combined") }
        let partial = ReportMath.partialIndex(keys, current: current)
        let balancesOnly = r.flag("balancesOnly")
        let value = r["combined"].long(balancesOnly ? "growth" : "netEarnings")
        let label = balancesOnly ? String(localized: "Change") : String(localized: "Net earnings")
        let series = ReportMiniSeries(label: String(localized: "Balance"), color: 0, values: values, texts: values.map { money($0, currency) })
        return ReportOverviewCard(
            id: ReportTopic.savings, figure: money(last.long("combined"), currency), negative: last.long("combined") < 0,
            note: "\(label) \(Investments.signed(value, currency))", noteTone: HoldingsPage.tone(value),
            bars: ReportMiniBarsModel(labels: keys.map { ReportMath.monthAbbrev($0) }, series: [series],
                                      titles: keys.enumerated().map { $0.offset == partial ? ReportMath.soFar(ReportMath.monthName($0.element)) : ReportMath.monthName($0.element) },
                                      short: [values.map { ReportMath.compactMoney(Double($0)) }], partial: partial))
    }
}

/// The Savings & Deposits report's sections, over the months and accounts the reports share.
struct SavingsReportBody: View {
    var model: SavingsReportModel
    /// Opens an account's own page.
    var account: (String) -> ReportNav
    @State private var pin: String?

    var body: some View {
        if model.empty {
            Section {
                ContentUnavailableView("No figures for these months", systemImage: "chart.bar.xaxis", description: Text("Choose another range or clear the filters."))
            }
        } else {
            sections
        }
    }

    @ViewBuilder private var sections: some View {
        // Balance and earnings share the month picked.
        let pinned = ReportMath.validPin(pin, in: model.balance.keys)
        let pin = Binding(get: { pinned }, set: { self.pin = $0 })
        ReportTilesSection(tiles: model.tiles, lead: true)
        Section {
            ReportColumnChart(model: model.balance, legend: model.balanceLegend, pin: pin).padding(.vertical, 6)
        } header: {
            ReportSectionHeader(title: String(localized: "Balance by Month"))
        }
        if let earnings = model.earnings {
            Section {
                ReportColumnChart(model: earnings, legend: model.earningsLegend, height: 190, pin: pin).padding(.vertical, 6)
            } header: {
                ReportSectionHeader(title: String(localized: "Earnings by Month"))
            }
        }
        if !model.accounts.isEmpty {
            Section {
                ForEach(model.accounts) { row in
                    let figure = ReportFigureRowView(row: ReportFigureRow(key: row.id, title: row.name, value: row.figure, subtitle: row.detail.isEmpty ? nil : row.detail))
                    if model.balancesOnly { figure }
                    else { NavigationLink(value: account(row.id)) { figure } }
                }
                if let total = model.savings { ReportFigureRowView(row: total) }
            } header: {
                ReportSectionHeader(title: String(localized: "Savings accounts"))
            }
        }
        if !model.certificates.isEmpty {
            Section {
                ForEach(model.certificates) { row in NavigationLink(value: account(row.account)) { certificate(row) } }
            } header: {
                ReportSectionHeader(title: String(localized: "Certificates"), figure: model.certificates.count > 1 ? model.locked : nil)
            }
        }
        if !model.goals.isEmpty {
            Section {
                ForEach(Array(model.goals.enumerated()), id: \.offset) { _, goal in SavingsGoalRow(goal: goal).padding(.vertical, 4) }
            } header: {
                ReportSectionHeader(title: String(localized: "Savings goals"))
            }
        }
        if !model.estimates.isEmpty {
            Section {
                ForEach(model.estimates) { ReportFigureRowView(row: $0) }
            } header: {
                ReportSectionHeader(title: String(localized: "Expected interest"), aside: String(localized: "Next 12 months"), figure: model.projected)
            } footer: {
                Text(model.incomplete ? "Forecast incomplete" : "An estimate from the rate and what's scheduled. Nothing is recorded until the bank pays.")
            }
        }
    }

    private func certificate(_ row: SavingsReportModel.Certificate) -> some View {
        CertificateLine(name: row.name, detail: row.detail, amount: row.figure, ends: row.maturity, standing: row.standing, due: row.due, soon: row.soon, share: row.share)
            .padding(.vertical, 2)
    }
}

/// After an investment report's own figures, which cover brokerage accounts: what each bank's
/// certificates come to, for the same months and accounts (the investments report's `termDeposits`).
struct DepositsPartModel: Equatable, Sendable {
    /// A bank's balance, over what its certificates earned.
    var rows: [ReportFigureRow]
    /// All of them, where there is more than one bank.
    var total: ReportFigureRow?
    /// Whether the report has investment accounts too.
    var beside: Bool

    init?(_ deposits: JSON, view: String, currency: String) {
        guard deposits.isObject else { return nil }
        // Allocation is of today; the others are of the months chosen.
        func row(_ key: String, _ title: String, _ r: JSON, _ style: ReportRowStyle = .plain) -> ReportFigureRow {
            let earned = view == "allocation" ? nil : "\(String(localized: "Net earnings")) \(Investments.signed(r.long("gain"), currency))"
            return ReportFigureRow(key: key, title: title, value: money(r.long("balance"), currency), subtitle: earned, style: style)
        }
        let banks = deposits.rows("allocation")
        rows = banks.map { row($0.text("accountId"), $0.text("name"), $0) }
        total = banks.count > 1 ? row("total", String(localized: "Total"), deposits["totals"], .total) : nil
        beside = deposits["combined"].long("brokerAccounts") > 0
    }
}

struct DepositsPartSection: View {
    var model: DepositsPartModel
    /// Opens an account's own page.
    var account: (String) -> ReportNav

    var body: some View {
        Section {
            ForEach(model.rows) { row in NavigationLink(value: account(row.key)) { ReportFigureRowView(row: row) } }
            if let total = model.total { ReportFigureRowView(row: total) }
        } header: {
            ReportSectionHeader(title: String(localized: "Term deposits"))
        } footer: {
            if model.beside { Text("The rest of this report covers investment accounts only.") }
        }
    }
}
