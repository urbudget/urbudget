import SwiftUI

// A month day by day (the desktop's MonthDays): what came in and went out through today, and from
// today what the Forecast expects, with the budget accounts' balance each day. Its figures add up:
// the balance at the start, known money in less known money out, bills and income from the plan
// and what the Forecast spreads over the days make the balance at the end. With changes not
// applied yet it's of the budget with them, as the rest of the planner is.

/// A month's days worked out from the Forecast's figures: beside the grid, and a phone's month.
struct PlanDays: Equatable {
    struct Item: Hashable {
        /// A payee, or what the plan expects: a category's bill, a payday, a loan payment.
        var label: String
        var amount: Int64
        /// From a target or expected income, rather than scheduled or entered.
        var planned: Bool
    }

    struct Day: Identifiable, Hashable {
        var date: String
        var moneyIn: Int64 = 0
        var moneyOut: Int64 = 0
        var items: [Item] = []
        /// The accounts' balance at its end, from today on.
        var balance: Int64?
        var today = false
        /// The lowest balance before the month's last day.
        var lowest = false
        var id: String { date }
        var number: Int { Int(date.suffix(2)) ?? 0 }
        var busy: Bool { !items.isEmpty || moneyIn != 0 || moneyOut != 0 }
    }

    var month: String
    var days: [Day]
    var tiles: [ReportTile]
    /// This month or a later one: the Forecast has something to say of it.
    var ahead: Bool
    /// How many days end below zero.
    var below: Int
    /// What the Forecast spreads over the days rather than dating: everyday spending, and expected
    /// income with no payday.
    var spread: Int64 = 0
    /// What that is: with expected income in it, or everyday spending alone.
    var spreadLabel = ""
    /// Nothing is expected to come in by the month's end: no expected income, none in the last
    /// months and nothing scheduled. A later month's balance could only fall, whatever the budget
    /// earns, so its days have none; this month's still starts from what's in the accounts.
    var noIncome = false

    init(_ data: ReportForecastData, month: String, today: String, currency: String, category: (String) -> String?) {
        self.month = month
        let current = String(today.prefix(7))
        ahead = month >= current
        let through = Dates.monthBounds(month).1
        let last = Int(through.suffix(2)) ?? 30
        let past = Dictionary(data.pastDays.map { ($0.date, $0) }, uniquingKeysWith: { first, _ in first })
        // The Forecast's line runs a day at a time from today.
        let line = month >= current ? ReportMath.days(from: today, through: through, limit: data.line.count) : []
        let places = Dictionary(line.enumerated().map { ($1, $0) }, uniquingKeysWith: { first, _ in first })
        func at(_ date: String) -> Int? { places[date].flatMap { data.line.indices.contains($0) ? $0 : nil } }
        let coming = month >= current ? data.comingUp.filter { $0.date.hasPrefix(month) } : []
        noIncome = ahead && data.ahead.incomeSource != "expected" && data.ahead.incomeMonthly == 0 && data.ahead.income == 0 && !data.comingUp.contains { $0.amount > 0 }
        let balanced = !noIncome || month == current
        var days = (1...last).map { number -> Day in
            let date = String(format: "%@-%02d", month, number)
            let items = coming.filter { $0.date == date }.map { row -> Item in
                Item(label: Self.label(row, category), amount: row.amount, planned: row.event == nil)
            }
            return Day(date: date, moneyIn: past[date]?.moneyIn ?? 0, moneyOut: past[date]?.moneyOut ?? 0, items: items, balance: balanced ? at(date).map { data.line[$0] } : nil,
                       today: date == today)
        }
        // The lowest day is worth a figure and a mark of its own only before the month's end: on
        // its last day it's the balance at the end.
        var low: Int?
        for i in days.indices { if let balance = days[i].balance, low.map({ balance < days[$0].balance! }) ?? true { low = i } }
        if let low, days[low].date != through { days[low].lowest = true }
        self.days = days
        below = days.filter { $0.balance.map { $0 < 0 } ?? false }.count

        func say(_ cents: Int64) -> String { money(cents, currency) }
        func tone(_ cents: Int64) -> ReportTone { cents < 0 ? .negative : .none }
        var tiles: [ReportTile] = []
        if month <= current {
            tiles.append(ReportTile(label: month == current ? String(localized: "In so far") : String(localized: "Money in"), value: say(data.pastDays.reduce(0) { $0 + $1.moneyIn })))
            tiles.append(ReportTile(label: month == current ? String(localized: "Out so far") : String(localized: "Money out"), value: say(data.pastDays.reduce(0) { $0 + $1.moneyOut })))
        }
        if ahead, let first = days.lazy.compactMap({ at($0.date) }).first, let end = at(through) {
            let start = first > 0 ? data.line[first - 1] : data.opening
            // Known money (scheduled or entered) as the Forecast counts it; bills and income from the plan apart.
            let known = coming.filter { $0.event != nil }.map(\.amount), dated = coming.filter { $0.event == nil }.reduce(0) { $0 + $1.amount }
            // What the Forecast spreads over these days rather than dating: the plan's change over
            // the month, less the dated bills and paydays also in it.
            func change(_ i: Int) -> Int64 { data.ahead.change.indices.contains(i) ? data.ahead.change[i] : 0 }
            spread = change(end) - change(first - 1) - dated
            spreadLabel = data.ahead.payday == nil && data.ahead.income > 0 ? String(localized: "Expected income less everyday spending") : String(localized: "Everyday spending")
            let entered = String(localized: "scheduled or entered")
            if balanced { tiles.append(ReportTile(label: month == current ? String(localized: "Today") : String(localized: "Balance at the start"), value: say(start), tone: tone(start))) }
            tiles.append(ReportTile(label: String(localized: "Known Cash In"), value: say(known.reduce(0) { $0 + max(0, $1) }), note: entered))
            tiles.append(ReportTile(label: String(localized: "Known Cash Out"), value: say(known.reduce(0) { $0 - min(0, $1) }), note: entered))
            if dated != 0 { tiles.append(ReportTile(label: String(localized: "Bills and income from your plan"), value: say(dated))) }
            if spread != 0 {
                tiles.append(ReportTile(label: spreadLabel, value: say(spread), note: String(localized: "spread evenly over the days")))
            }
            if let lowest = days.first(where: \.lowest), let balance = lowest.balance {
                tiles.append(ReportTile(label: String(localized: "Lowest Balance"), value: say(balance), note: lowest.today ? String(localized: "today") : Money.date(lowest.date), tone: tone(balance)))
            }
            if balanced { tiles.append(ReportTile(label: String(localized: "Balance at the end"), value: say(data.line[end]), tone: tone(data.line[end]))) }
        }
        self.tiles = tiles
    }

    private static func label(_ row: ReportForecastItem, _ category: (String) -> String?) -> String {
        if let payee = row.event?.payee, !payee.isEmpty { return payee }
        switch row.planned?.kind {
        case "income": return String(localized: "Payday")
        case "loan": return String(localized: "Loan payment")
        default: return (row.planned?.categoryId ?? row.event?.categoryId).flatMap(category) ?? String(localized: "Bill")
        }
    }
}

extension PlanDays {
    /// A month's days, of the budget with `edits` made in it.
    @MainActor static func read(_ store: BudgetStore, month: String, current: String, spending: String, edits: [PlanEdit]) async throws -> PlanDays {
        let today = Dates.today, currency = store.currency
        let steps = edits.isEmpty ? [] : try await store.plan(from: month, to: month, spending: spending, edits: edits.map(\.json)).steps
        let data = try await store.forecastDays(from: month <= current ? "\(month)-01" : nil, through: Dates.monthBounds(month).1, steps: steps)
        let budget = store.budget
        return PlanDays(data, month: month, today: today, currency: currency) { budget?.row("categories", id: $0)?.text("name") }
    }
}

/// A month day by day beside the grid. Its heading and its buttons are its own, with no navigation bar.
struct PlanDaysView: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var planner: Planner
    @State private var loaded = Loaded<PlanDays>()
    @State private var attempts = 0
    @State private var picked: String?

    private struct Ask: Hashable {
        var version: DayVersion
        var edits: [PlanEdit]
        var hidden: Bool
    }

    var body: some View {
        let month = planner.days ?? planner.current
        let ask = Ask(version: DayVersion(store.version), edits: month >= planner.current ? planner.draft.edits : [], hidden: AmountPrivacy.shared.hidden)
        VStack(spacing: 0) {
            PlanPaneHead(title: String(localized: "\(Dates.monthLabel(month)) day by day")) {
                steps
                Button { planner.show(days: nil) } label: { Image(systemName: "xmark").frame(width: 36, height: 36).contentShape(Rectangle()) }
                    .accessibilityLabel(Text("Close"))
            }
            page(month)
        }
        .background(Color.groupedBackground)
        .loadPage("planner.days", scope: month, version: ask, attempt: attempts, into: $loaded) {
            try await PlanDays.read(store, month: month, current: planner.current, spending: planner.spending, edits: ask.edits)
        }
        .onChange(of: month) { _, _ in picked = nil }
    }

    @ViewBuilder private var steps: some View {
        let months = planner.plan?.months.map(\.month) ?? []
        let at = planner.days.flatMap { months.firstIndex(of: $0) }
        Button { planner.stepDays(-1) } label: { Image(systemName: "chevron.backward").frame(minWidth: 36, minHeight: 36).contentShape(Rectangle()) }
            .disabled(at.map { $0 <= 0 } ?? true)
            .accessibilityLabel(Text("Previous month"))
        Button { planner.stepDays(1) } label: { Image(systemName: "chevron.forward").frame(minWidth: 36, minHeight: 36).contentShape(Rectangle()) }
            .disabled(at.map { $0 >= months.count - 1 } ?? true)
            .accessibilityLabel(Text("Next month"))
    }

    private func page(_ month: String) -> some View {
        ScrollViewReader { scroller in
            AppList {
                if let days = loaded.value, days.month == month {
                    if days.noIncome { PlanIncomeAsk(planner: planner) }
                    ReportTilesSection(tiles: days.tiles)
                    Section {
                        DaysGrid(days: days, picked: picked) { day in
                            picked = picked == day ? nil : day
                            guard picked != nil else { return }
                            withAnimation(reduceMotion ? nil : .snappy(duration: 0.3)) { scroller.scrollTo(day, anchor: .center) }
                        }
                        .listRowInsets(EdgeInsets(top: 10, leading: 8, bottom: 10, trailing: 8))
                    } header: {
                        if let hint = hint(days) {
                            Text(hint).font(.footnote).foregroundStyle(days.below > 0 ? Color.urNegative : Color.secondary).textCase(nil)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    let shown = days.days.filter { $0.busy || $0.lowest || $0.today || $0.date == picked }
                    if !shown.isEmpty {
                        Section { ForEach(shown) { day in DayRow(day: day, lit: day.date == picked).id(day.date) } }
                    }
                } else if let error = loaded.error {
                    PlannerFailure(problem: error) { attempts += 1 }
                }
            }
            .groupedList()
            .heldStill(loaded.running && loaded.value?.month == month && !loaded.current)
        }
        .pageProgress(loaded)
    }

    /// With no income, what's missing is said above, where it can be added.
    private func hint(_ days: PlanDays) -> String? {
        guard days.ahead else { return String(localized: "What came in and went out each day.") }
        if days.noIncome { return nil }
        return days.below > 0 ? String(localized: "Your budget accounts' balance would be below zero on \(days.below) days.", locale: .app)
            : String(localized: "From today: what's scheduled, bills from targets, paydays and your budget accounts' balance at the end of each day.")
    }
}

/// Asks for the income a month's days have none of, which opens to be typed.
struct PlanIncomeAsk: View {
    var planner: Planner

    var body: some View {
        Section {
            VStack(alignment: .leading, spacing: 4) {
                Text("What do you expect to earn?").font(.headline).accessibilityAddTraits(.isHeader)
                Text("Until you add your income, the days only show what goes out.").font(.subheadline).foregroundStyle(Color.secondary)
                Button { planner.openIncome(planner.current) } label: { Text("Add income").fontWeight(.semibold).lineLimit(1) }
                    .buttonStyle(.borderedProminent).buttonBorderShape(.capsule).padding(.top, 8)
            }
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.vertical, 6)
        }
    }
}

/// A pane's own heading, where it has no navigation bar.
struct PlanPaneHead<Buttons: View>: View {
    var title: String
    @ViewBuilder var buttons: Buttons

    var body: some View {
        HStack(spacing: 4) {
            Text(title).font(.headline).lineLimit(2).accessibilityAddTraits(.isHeader)
            Spacer(minLength: 8)
            buttons
        }
        .buttonStyle(.plain)
        .fontWeight(.semibold)
        .foregroundStyle(Color.primary)
        .padding(.leading, 16)
        .padding(.trailing, 8)
        .padding(.vertical, 10)
    }
}

/// The month's days as a calendar: each its balance from today on, and what it came to before.
private struct DaysGrid: View {
    @Environment(BudgetStore.self) private var store
    var days: PlanDays
    var picked: String?
    var pick: (String) -> Void
    @ScaledMetric(relativeTo: .caption2) private var height: CGFloat = 50

    var body: some View {
        let start = ReportMath.localeWeekStart()
        let cells = ReportMonthCalendar.cells(days.month, weekStart: start)
        let byDate = Dictionary(uniqueKeysWithValues: days.days.map { ($0.date, $0) })
        VStack(spacing: 4) {
            HStack(spacing: 4) {
                ForEach(0..<7, id: \.self) { i in
                    Text(ReportMath.weekdayName(start + i, short: true)).font(.caption2).foregroundStyle(Color.secondary).lineLimit(1).minimumScaleFactor(0.6)
                        .frame(maxWidth: .infinity)
                }
            }
            .accessibilityHidden(true)
            ForEach(Array(stride(from: 0, to: cells.count, by: 7)), id: \.self) { row in
                HStack(spacing: 4) {
                    ForEach(row..<row + 7, id: \.self) { i in
                        if cells.indices.contains(i), let date = cells[i], let day = byDate[date] {
                            Button { pick(date) } label: { square(day) }
                                .buttonStyle(.plain)
                                .accessibilityLabel(DayRow.words(day, store.currency))
                                .accessibilityAddTraits(picked == date ? .isSelected : [])
                        } else {
                            Color.clear.frame(maxWidth: .infinity).frame(height: height).accessibilityHidden(true)
                        }
                    }
                }
            }
        }
    }

    private func square(_ day: PlanDays.Day) -> some View {
        let below = day.balance.map { $0 < 0 } ?? false
        let net = day.moneyIn - day.moneyOut
        let value = day.balance ?? (net != 0 ? net : nil)
        return VStack(spacing: 2) {
            Text(verbatim: "\(day.number)")
                .font(.caption.weight(day.today ? .bold : .medium))
                .foregroundStyle(day.today ? Color.white : day.balance == nil && value == nil ? Color.secondary : Color.primary)
                .padding(.horizontal, 6).padding(.vertical, 1)
                .background { if day.today { Capsule().fill(Color.urAccent) } }
            Text(value.map { ReportMath.compactMoney(Double($0)) } ?? " ")
                .font(.caption2).monospacedDigit().lineLimit(1).minimumScaleFactor(0.6)
                .foregroundStyle(below ? Color.urNegative : day.balance == nil && net > 0 ? Color.urPositive : Color.secondary)
            HStack(spacing: 2) {
                if day.items.contains(where: { $0.amount > 0 }) { Circle().fill(Color.urPositive) }
                if day.items.contains(where: { $0.amount < 0 && !$0.planned }) { Circle().fill(Color.secondary) }
                if day.items.contains(where: { $0.amount < 0 && $0.planned }) { Circle().fill(Color.urAccent) }
            }
            .frame(height: 4)
        }
        .frame(maxWidth: .infinity)
        .frame(height: height)
        .background(below ? Color.urNegative.opacity(0.13) : Color.groupedBackground, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
        .overlay {
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .strokeBorder(picked == day.date ? Color.primary : day.lowest ? Color.urWarning : .clear, lineWidth: picked == day.date ? 2 : 1.5)
        }
        .contentShape(Rectangle())
    }
}

/// A day with something in it: what came in and went out, or what's expected, and its balance.
private struct DayRow: View {
    @Environment(BudgetStore.self) private var store
    var day: PlanDays.Day
    var lit: Bool

    var body: some View {
        let currency = store.currency
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                Text(Money.date(day.date)).font(.subheadline.weight(.semibold))
                if day.today { tag("Today", .urAccent) }
                if day.lowest { tag("Lowest Balance", .urWarning) }
                Spacer(minLength: 0)
            }
            if day.moneyIn > 0 { line(String(localized: "Money in"), Money.plus(day.moneyIn, currency: currency), .urPositive) }
            if day.moneyOut > 0 { line(String(localized: "Money out"), money(-day.moneyOut, currency), .primary) }
            ForEach(Array(day.items.enumerated()), id: \.offset) { _, item in
                line(item.label, item.amount > 0 ? Money.plus(item.amount, currency: currency) : money(item.amount, currency), item.amount > 0 ? .urPositive : .primary)
            }
            if let balance = day.balance {
                line(String(localized: "Balance"), money(balance, currency), balance < 0 ? .urNegative : .secondary, quiet: true)
            }
        }
        .listRowBackground(lit ? Color.urAccent.opacity(0.12) : Color.cardBackground)
        .accessibilityElement(children: .combine)
    }

    private func tag(_ words: LocalizedStringKey, _ color: Color) -> some View {
        Text(words).font(.caption2.weight(.semibold)).foregroundStyle(color).padding(.horizontal, 7).padding(.vertical, 2).background(color.opacity(0.14), in: Capsule())
    }

    private func line(_ label: String, _ value: String, _ color: Color, quiet: Bool = false) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text(label).foregroundStyle(quiet ? Color.secondary : Color.primary).lineLimit(2)
            Spacer(minLength: 8)
            Text(amounts: value).monospacedDigit().foregroundStyle(color).fixedSize()
        }
        .font(.subheadline)
    }

    /// A day for VoiceOver in the calendar: its date, and its balance or what it came to.
    static func words(_ day: PlanDays.Day, _ currency: String) -> String {
        let value = day.balance ?? (day.moneyIn - day.moneyOut)
        return [Money.date(day.date), day.today ? String(localized: "Today") : nil, day.lowest ? String(localized: "Lowest Balance") : nil,
                day.balance == nil && value == 0 ? nil : "\(day.balance == nil ? "" : String(localized: "Balance") + " ")\(AmountPrivacy.spoken(Money.plain(value, currency: currency)))"]
            .compactMap { $0 }.joined(separator: ", ")
    }
}
