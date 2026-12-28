import SwiftUI
import UniformTypeIdentifiers

/// A card's title over the list section, with an optional line under it. With `figure`, the
/// section's own total stands across from the title, as the Accounts page's sections have theirs.
struct ReportSectionHeader: View {
    var title: String
    var aside: String? = nil
    var figure: String? = nil
    var tone: ReportTone = .none
    @Environment(\.reportUnseen) private var unseen
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.headline).foregroundStyle(Color.primary)
                // A month pinned or stepped to rolls its name in; with Reduce Motion it is simply there.
                if let aside {
                    Text(aside).font(.footnote).foregroundStyle(Color.secondary)
                        .contentTransition(reduceMotion ? .identity : .numericText())
                }
            }
            if let figure {
                Spacer(minLength: 8)
                // A hidden figure is read "Amount hidden" (AmountPrivacy), never as bullets.
                Text(amounts: figure).font(.headline).monospacedDigit().lineLimit(1).minimumScaleFactor(0.8)
                    .foregroundStyle(tone == .negative ? Color.urNegative : tone == .positive ? Color.urPositive : Color.primary)
            }
        }
        .opacity(unseen ? 0 : 1)
        .textCase(nil)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
        .accessibilityHidden(unseen)
    }
}

private struct ReportUnseenKey: EnvironmentKey {
    static let defaultValue = false
}

extension EnvironmentValues {
    /// The report is standing in, unseen, for the one being fetched, so the page keeps its
    /// length meanwhile: its headings hide with its rows.
    var reportUnseen: Bool {
        get { self[ReportUnseenKey.self] }
        set { self[ReportUnseenKey.self] = newValue }
    }
}

private struct ReportFiguresForKey: EnvironmentKey {
    static let defaultValue = 0
}

extension EnvironmentValues {
    /// The months and filters the report on screen is for, as one number. When it changes under
    /// a view that stays (the period stepped, an account ticked), the headline figures roll to
    /// the new ones and the ring turns to them (`ReportTileCard`, `ReportDonut`). The movement
    /// is theirs alone: the list's rows change in place, with none of it.
    var reportFiguresFor: Int {
        get { self[ReportFiguresForKey.self] }
        set { self[ReportFiguresForKey.self] = newValue }
    }
}

/// A slice picked on a ring, with the slices it was picked among. It counts only while the ring
/// still shows those: new figures (another period, an edit, another way of splitting them) are
/// drawn with nothing picked, and there is nothing to clear once they have been.
struct ReportRingPick {
    var key: String
    var among: [ReportSlice]

    /// The key of the slice picked, where `slices` are the ones it was picked among.
    func slice(on slices: [ReportSlice]) -> String? { among == slices ? key : nil }
}

/// A heading or a footnote of a report's section, which a list draws outside the section's rows:
/// it hides with them while the report stands in unseen, from VoiceOver too.
private struct ReportHiddenWhileUnseen: ViewModifier {
    @Environment(\.reportUnseen) private var unseen

    func body(content: Content) -> some View {
        content.opacity(unseen ? 0 : 1).accessibilityHidden(unseen)
    }
}

extension View {
    func hiddenWhileUnseen() -> some View { modifier(ReportHiddenWhileUnseen()) }
}

/// The headline figures as their own section, on the grouped background. With `lead`, the
/// first stands across the page over the others.
struct ReportTilesSection: View {
    var tiles: [ReportTile]
    var lead = false

    var body: some View {
        if !tiles.isEmpty {
            Section {
                ReportTilesView(tiles: tiles, lead: lead)
                    .listRowInsets(EdgeInsets())
                    .listRowBackground(Color.clear)
            }
        }
    }
}

/// What a report body can ask of its page.
struct ReportActions {
    /// The navigation value for the transactions behind a figure, in the page's range and filters.
    var drill: (ReportDrillTarget) -> ReportNav
    var navigate: (ReportNav) -> Void
    /// The navigation value for one month's balance sheet, in the page's account filter.
    var statement: (String) -> ReportNav
    var toggleChart: (String) -> Void
    var scrollTo: (String) -> Void
}

private struct ReportRowSection: Identifiable {
    var id: String
    var title: String?
    var rows: [ReportFigureRow]
}

/// A report table's rows as list sections: a section row starts one, and the net rows at the end get their own.
private func reportRowSections(_ rows: [ReportFigureRow], key: String) -> [ReportRowSection] {
    var out: [ReportRowSection] = []
    var current = ReportRowSection(id: "\(key):start", title: nil, rows: [])
    for row in rows {
        if row.style == .section {
            if !current.rows.isEmpty || current.title != nil { out.append(current) }
            current = ReportRowSection(id: "\(key):\(row.key)", title: row.title, rows: [])
        } else {
            if row.style == .net, let last = current.rows.last, last.style != .net {
                out.append(current)
                current = ReportRowSection(id: "\(key):\(row.key)", title: nil, rows: [])
            }
            current.rows.append(row)
        }
    }
    if !current.rows.isEmpty || current.title != nil { out.append(current) }
    return out
}

/// A row that opens what's behind it, or just the row.
private struct ReportLinkRow<Label: View>: View {
    var value: ReportNav?
    @ViewBuilder var label: () -> Label

    var body: some View {
        if let value {
            NavigationLink(value: value) { label() }
        } else {
            label()
        }
    }
}

/// A list's rows: a list of nine or more shows six until the rest are asked for (`ReportMath.folds`):
/// "Show all N" opens it, and "Show fewer" folds it again.
private struct ReportFold<Row: Identifiable, Content: View>: View {
    var rows: [Row]
    @ViewBuilder var content: (Row) -> Content
    @State private var open = false

    var body: some View {
        let count = rows.count
        ForEach(ReportMath.folded(rows, open: open)) { row in content(row) }
        if ReportMath.folds(count) {
            Button(open ? String(localized: "Show fewer") : String(localized: "Show all \(count)", locale: .app)) {
                withAnimation(.snappy) { open.toggle() }
            }
            .font(.subheadline.weight(.semibold))
        }
    }
}

/// A report's rows, folded at six; its totals, and a sentence about them, stay in view under
/// them. With `link`, a row opens what's behind it.
private struct ReportFigureList: View {
    var rows: [ReportFigureRow]
    var link: ((ReportFigureRow) -> ReportNav?)? = nil

    var body: some View {
        ReportFold(rows: rows.filter { !ReportMath.staysInView($0.style) }) { row in
            ReportLinkRow(value: link.flatMap { $0(row) }) { ReportFigureRowView(row: row) }
        }
        ForEach(rows.filter { ReportMath.staysInView($0.style) }) { ReportFigureRowView(row: $0) }
    }
}

/// Lays out a report's body as list sections.
struct ReportBodyView: View {
    var report: ReportBody
    var actions: ReportActions
    @Binding var byGroup: Bool
    /// Spending by category in place of by group, on the Category view.
    @Binding var byCategory: Bool
    var payees: [ReportPayeeRow]
    @Binding var payeeQuery: String

    var body: some View {
        switch report {
        case .categories(let model): ReportCategoryBody(model: model, actions: actions, byCategory: $byCategory)
        case .payees(let model): ReportPayeeBody(model: model, actions: actions, rows: payees, query: $payeeQuery)
        case .trends(let model): ReportOverTimeBody(model: model, actions: actions, byGroup: $byGroup)
        case .calendar(let model): ReportCalendarBody(model: model, actions: actions)
        case .incomeExpense(let model): ReportIncomeExpenseBody(model: model)
        case .income(let model): ReportIncomeBody(model: model, actions: actions)
        case .cashflow(let model): ReportCashFlowBody(model: model)
        case .networth(let model): ReportNetWorthBody(model: model, actions: actions)
        case .balance(let model): ReportBalanceSheetBody(model: model)
        case .balances(let model): ReportBalancesBody(model: model, actions: actions)
        case .age(let model): ReportAgeBody(model: model)
        case .performance(let model): ReportPerformanceBody(model: model)
        case .allocation(let model): ReportAllocationBody(model: model)
        case .investmentIncome(let model): ReportInvestmentIncomeBody(model: model)
        }
    }
}

private struct ReportCategoryBody: View {
    var model: ReportCategoryModel
    var actions: ReportActions
    @Binding var byCategory: Bool
    /// The slice picked on the ring; the rows under it are marked with it.
    @State private var pick: ReportRingPick?

    var body: some View {
        // New figures start with nothing picked: a pick counts on the slices it was made among.
        let picked = pick?.slice(on: model.slices)
        // A row in the "Other" slice is picked with it.
        let others = Set(model.rows.filter { $0.color == ReportColors.other }.map(\.key))
        ReportTilesSection(tiles: model.tiles)
        Section {
            // The groups, or every category on the one ring; a group opened from here shows its own.
            if model.group == nil && model.category == nil {
                Picker("Spending by", selection: $byCategory) {
                    Text("Group").tag(false)
                    Text("Category").tag(true)
                }
                .pickerStyle(.segmented)
                // The switch sits over the ring as part of it, with no line between them.
                .listRowSeparator(.hidden)
            }
            if model.rows.isEmpty {
                ContentUnavailableView("No spending", systemImage: "chart.pie", description: Text("No spending in these months."))
            } else {
                ReportDonut(slices: model.slices, centerValue: model.centerValue, centerLabel: model.centerLabel, picked: picked,
                            onPick: { key in pick = key.map { ReportRingPick(key: $0, among: model.slices) } },
                            onOpen: { key in
                                pick = nil
                                if let value = link(key) { actions.navigate(value) }
                            },
                            openLabel: openLabel(picked))
                .padding(.vertical, 8)
                ReportFold(rows: model.rows) { row in
                    ReportLinkRow(value: link(row.key)) {
                        ReportBarRowView(row: row, picked: picked.map { $0 == row.key || ($0 == "__other" && others.contains(row.key)) })
                    }
                }
                // Every transaction of the category that's open, whatever its subcategory.
                if let category = model.category {
                    NavigationLink(value: actions.drill(ReportDrillTarget(title: model.centerLabel, dimension: "category", key: category))) {
                        Label("See transactions", systemImage: "list.bullet.rectangle")
                    }
                }
            }
        } header: {
            ReportSectionHeader(title: title)
        } footer: {
            Text(model.help).hiddenWhileUnseen()
        }
        if let changes = model.changes {
            Section {
                if changes.rows.isEmpty {
                    Text("Spending matched the average.").foregroundStyle(Color.secondary)
                } else {
                    ReportFold(rows: changes.rows) { ReportDivergingRowView(row: $0) }
                }
            } header: {
                ReportSectionHeader(title: changes.title, aside: changes.aside)
            } footer: {
                if !changes.rows.isEmpty { ReportLegendView(items: changes.legend).padding(.top, 2).hiddenWhileUnseen() }
            }
        }
        if let months = model.months { ReportSubcategoryMonthsSection(model: months, actions: actions) }
    }

    private var title: String {
        if model.category != nil { return String(localized: "Spending by Subcategory") }
        return model.group.map(ReportMath.groupLabel) ?? (model.flat ? String(localized: "Spending by Category") : String(localized: "Spending by Group"))
    }

    /// What the picked slice opens.
    private func openLabel(_ picked: String?) -> String {
        guard model.group != nil || model.flat || model.category != nil else { return String(localized: "See categories") }
        return picked.map(model.deeper.contains) == true ? String(localized: "See subcategories") : String(localized: "See transactions")
    }

    /// A group opens its categories; a category opens its subcategories when some of its spending
    /// is under one, else its transactions; a subcategory opens its transactions.
    private func link(_ key: String) -> ReportNav? {
        guard key != "__other" else { return nil }
        if let category = model.category {
            return actions.drill(ReportDrillTarget(title: model.centerLabel, dimension: "category", key: category, subcategory: SubcategoryChoice(key: key)))
        }
        guard model.group != nil || model.flat else { return .report("categories", group: key) }
        if model.deeper.contains(key) { return .report("categories", group: model.group, category: key) }
        let label = model.rows.first { $0.key == key }?.label ?? key
        return actions.drill(ReportDrillTarget(title: label, dimension: "category", key: key))
    }
}

/// An open category month by month, stacked by subcategory; a month picked lists what it was spent on.
private struct ReportSubcategoryMonthsSection: View {
    var model: ReportSubcategoryMonths
    var actions: ReportActions
    @State private var pin: String?

    var body: some View {
        Section {
            VStack(alignment: .leading, spacing: 10) {
                ReportColumnChart(model: model.chart, legend: model.legend, pin: $pin)
                PointStepper(keys: model.chart.keys, titles: model.chart.titles, pin: $pin)
            }
            .padding(.vertical, 6)
            if let pin, let rows = model.picked[pin], !rows.isEmpty {
                ReportFigureList(rows: rows, link: { $0.drill.map(actions.drill) })
            }
        } header: {
            ReportSectionHeader(title: String(localized: "Spending by Month"))
        }
    }
}

private struct ReportPayeeBody: View {
    var model: ReportPayeeModel
    var actions: ReportActions
    var rows: [ReportPayeeRow]
    @Binding var query: String
    /// The tile picked on the map.
    @State private var picked: String?

    var body: some View {
        let chosen = model.map.first { $0.key == picked }
        ReportTilesSection(tiles: model.tiles)
        Section {
            if model.map.isEmpty {
                ContentUnavailableView("No payees", systemImage: "storefront", description: Text("No payees with net spending in these months."))
            } else {
                VStack(alignment: .leading, spacing: 8) {
                    ReportTreemap(items: model.map, picked: picked, onPick: { picked = $0?.key }, onOpen: open)
                    if model.legend.count > 1 { ReportLegendView(items: model.legend, tiles: true) }
                    if let chosen { PickedPayee(item: chosen) { open(chosen) } }
                }
                .padding(.vertical, 6)
                .listRowInsets(EdgeInsets(top: 8, leading: 12, bottom: 8, trailing: 12))
                .onChange(of: model.map) { picked = nil }
            }
            if let more = model.more {
                Button { actions.scrollTo("payees:all") } label: {
                    Label(more, systemImage: "arrow.down").font(.subheadline.weight(.semibold))
                }
            }
        } header: {
            ReportSectionHeader(title: model.title, aside: model.aside)
        } footer: {
            Text(model.help).hiddenWhileUnseen()
        }
        Section {
            // The search is a row over the payees it narrows, as on the desktop. A search bar put
            // on the page for this view alone made the whole page anew, its list built again, each
            // time the view was chosen or left.
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass").foregroundStyle(Color.secondary)
                TextField("Find a payee", text: $query)
                    .submitLabel(.search)
                    .autocorrectionDisabled()
                    #if canImport(UIKit)
                    .textInputAutocapitalization(.never)
                    #endif
                if !query.isEmpty {
                    Button { query = "" } label: {
                        Image(systemName: "xmark.circle.fill").foregroundStyle(Color.secondary)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Clear")
                }
            }
            .id("payees:all")
            Text(countText)
                .font(.footnote).foregroundStyle(Color.secondary)
            if rows.isEmpty && !query.trimmingCharacters(in: .whitespaces).isEmpty {
                ContentUnavailableView.search(text: query)
            }
            ReportFold(rows: rows) { payee in
                NavigationLink(value: actions.drill(ReportDrillTarget(title: payee.label, dimension: "payee", key: payee.name))) {
                    HStack(spacing: 10) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(payee.label).lineLimit(1)
                            Text(amounts: payee.detail).font(.footnote).monospacedDigit().foregroundStyle(Color.secondary).lineLimit(2)
                        }
                        Spacer(minLength: 8)
                        Text(amounts: payee.amountText).fontWeight(.medium).monospacedDigit().lineLimit(1)
                    }
                    .accessibilityElement(children: .combine)
                }
            }
        } header: {
            ReportSectionHeader(title: String(localized: "All Payees"))
        }
    }

    private func open(_ item: ReportTreemapItem) {
        picked = nil
        actions.navigate(actions.drill(ReportDrillTarget(title: item.label, dimension: "payee", key: item.key)))
    }

    /// "12 payees", or "3 of 12 payees" while searching.
    private var countText: String {
        query.isEmpty ? String(localized: "\(model.rows.count) payees", locale: .app)
            : String(localized: "\(rows.count) of \(model.rows.count) payees", locale: .app)
    }
}

/// The payee picked on the map: its figures, and the way to its transactions.
private struct PickedPayee: View {
    var item: ReportTreemapItem
    var open: () -> Void

    var body: some View {
        Button(action: open) {
            HStack(spacing: 10) {
                RoundedRectangle(cornerRadius: 2, style: .continuous).fill(ReportPalette.tile(item.color)).frame(width: 10, height: 10)
                VStack(alignment: .leading, spacing: 2) {
                    HStack {
                        Text(item.label).fontWeight(.semibold).lineLimit(1)
                        Spacer(minLength: 8)
                        Text(amounts: item.valueText).fontWeight(.semibold).monospacedDigit().lineLimit(1)
                    }
                    Text("\(item.detail) · \(item.more)").font(.footnote).monospacedDigit().foregroundStyle(Color.secondary).lineLimit(2)
                    Text("See transactions").font(.footnote.weight(.semibold)).foregroundStyle(Color.urAccent)
                }
                Image(systemName: "chevron.forward").font(.footnote.weight(.semibold)).foregroundStyle(Color.urAccent)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 10)
            .background(Color.insetBackground, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .foregroundStyle(Color.primary)
        .accessibilityElement(children: .combine)
        .accessibilityHint("Shows this payee's transactions")
    }
}

private struct ReportOverTimeBody: View {
    var model: ReportOverTimeModel
    var actions: ReportActions
    @Binding var byGroup: Bool

    @State private var pin: String?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ReportTilesSection(tiles: model.tiles)
        Section {
            Picker("Show", selection: $byGroup) {
                Text("By Group").tag(true)
                Text("Total").tag(false)
            }
            .pickerStyle(.segmented)
            if model.chart.empty {
                ContentUnavailableView("No spending", systemImage: "chart.bar", description: Text("No spending in these months."))
            } else {
                VStack(alignment: .leading, spacing: 10) {
                    ReportColumnChart(model: model.chart, legend: model.legend, pin: $pin)
                    PointStepper(keys: model.chart.keys, titles: model.chart.titles, pin: $pin)
                }
                .padding(.vertical, 6)
            }
        } header: {
            ReportSectionHeader(title: String(localized: "Spending by Month"))
        }
        // Each month as a bar in the chart's colours. A tap picks it on the chart and writes its groups out.
        if !model.chart.empty {
            Section {
                ReportFold(rows: model.rows.filter { !ReportMath.staysInView($0.style) }) { row in
                    ReportPinRow(on: pin == row.key) {
                        withAnimation(reduceMotion ? nil : .easeOut(duration: 0.16)) { pin = pin == row.key ? nil : row.key }
                    } label: {
                        ReportFigureRowView(row: row, split: model.splits[row.key], open: pin == row.key)
                    }
                }
                ForEach(model.rows.filter { ReportMath.staysInView($0.style) }) { ReportFigureRowView(row: $0, split: model.splits[$0.key], open: true) }
            } header: {
                ReportSectionHeader(title: String(localized: "By Month"))
            }
        }
        // The pinned month's categories, largest first, each opening its transactions that month (as
        // on the desktop): after the months, so the one tapped stays where it is.
        if let pin, let picked = model.monthCategories[pin], !picked.isEmpty {
            Section {
                ReportFigureList(rows: picked, link: { $0.drill.map(actions.drill) })
            } header: {
                ReportSectionHeader(title: String(localized: "Spending by Category"),
                                    aside: model.chart.keys.firstIndex(of: pin).flatMap { model.chart.titles.indices.contains($0) ? model.chart.titles[$0] : nil } ?? ReportMath.monthName(pin))
            }
        }
    }
}

/// A row that picks its month on the chart above it, tinted across while it's the one picked.
private struct ReportPinRow<Label: View>: View {
    var on: Bool
    var tap: () -> Void
    @ViewBuilder var label: () -> Label

    var body: some View {
        Button(action: tap) { label().contentShape(Rectangle()) }
            .buttonStyle(.plain)
            .accessibilityAddTraits(on ? .isSelected : [])
            .listRowBackground(Color.cardBackground.overlay(Color.urAccent.opacity(on ? 0.12 : 0)))
    }
}

/// The month calendar: a tap picks a day and says what it spent; a second tap, or the link, opens it.
private struct ReportHeatPanel: View {
    var heat: ReportHeatModel
    var onDrill: (Int) -> Void
    @State private var day = -1

    var body: some View {
        let chosen = heat.days.indices.contains(day)
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline) {
                Text(caption)
                    .font(.footnote)
                    .foregroundStyle(chosen ? .primary : .secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                if chosen && heat.spent[day] {
                    Button("See transactions") { onDrill(day) }
                        .font(.footnote.weight(.semibold))
                        .buttonStyle(.borderless)
                }
            }
            .frame(minHeight: 22)
            ReportMonthCalendar(model: heat, selected: day) { index in
                if index == day { if heat.spent[index] { onDrill(index) } } else { day = index }
            }
            ReportHeatLegend()
        }
        .padding(.vertical, 6)
        .sensoryFeedback(.selection, trigger: day)
        .onChange(of: heat.days) { day = -1 }
        .onTapAway { if day != -1 { day = -1 } }
    }

    /// The chosen day ("Thursday 2026-10-01 · 12.00 spent"), or how to choose one.
    private var caption: String {
        guard heat.days.indices.contains(day) else { return String(localized: "Tap a day for its spending, and again for its transactions.") }
        let amount = heat.amounts[day]
        let spent = heat.spent[day] ? String(localized: "\(amount) spent") : String(localized: "\(amount) nothing spent")
        return "\(heat.titles[day]) · \(spent)"
    }
}

private struct ReportCalendarBody: View {
    var model: ReportCalendarModel
    var actions: ReportActions

    var body: some View {
        ReportTilesSection(tiles: model.tiles)
        Section {
            if let heat = model.heat {
                ReportHeatPanel(heat: heat) { index in
                    let day = heat.days[index]
                    actions.navigate(actions.drill(ReportDrillTarget(title: heat.titles[index], dimension: "day", key: day, from: day, to: day)))
                }
            } else {
                ContentUnavailableView("Not started yet", systemImage: "calendar", description: Text("These months haven't started yet."))
            }
        } header: {
            ReportSectionHeader(title: String(localized: "Spending by Day"))
        }
        Section {
            ReportColumnChart(model: model.weekdays, height: 200).padding(.vertical, 6)
        } header: {
            ReportSectionHeader(title: String(localized: "By Day of the Week"), aside: String(localized: "Average spent"))
        }
        Section {
            if model.biggest.isEmpty { Text("No spending in these months.").foregroundStyle(Color.secondary) }
            ReportFigureList(rows: model.biggest, link: { $0.drill.map(actions.drill) })
        } header: {
            ReportSectionHeader(title: String(localized: "Highest-Spending Days"))
        }
    }
}

/// A table section's rows, a group's categories under a disclosure. With `folds`, six of them
/// show until the rest are asked for, and the section's totals stay in view under them.
private struct ReportTableRows: View {
    var rows: [ReportFigureRow]
    var children: [String: [ReportFigureRow]]
    var folds: Bool

    var body: some View {
        if folds {
            ReportFold(rows: rows.filter { !ReportMath.staysInView($0.style) }) { row in line(row) }
            ForEach(rows.filter { ReportMath.staysInView($0.style) }) { row in line(row) }
        } else {
            // A statement stays open, but a list inside it (a section's holdings) folds as lists do.
            ForEach(ReportMath.foldRuns(rows)) { run in
                if run.folds {
                    ReportFold(rows: run.rows) { row in line(row) }
                } else {
                    ForEach(run.rows) { row in line(row) }
                }
            }
        }
    }

    @ViewBuilder private func line(_ row: ReportFigureRow) -> some View {
        if let expand = row.expand, let kids = children[expand], !kids.isEmpty {
            DisclosureGroup {
                // A group and its own rows read as one block on their line: no rule between them, only after the last.
                ForEach(kids) { kid in
                    ReportFigureRowView(row: kid, last: kid.id == kids.last?.id)
                        .listRowSeparator(.hidden, edges: kid.id == kids.last?.id ? .top : .all)
                }
            } label: {
                ReportFigureRowView(row: row)
            }
        } else {
            let last = row.style == .child && !followedByChild.contains(row.id)
            ReportFigureRowView(row: row, last: last)
                .listRowSeparator(.hidden, edges: row.style == .child ? (last ? .top : .all) : followedByChild.contains(row.id) ? .bottom : [])
        }
    }

    /// The rows another of a group's rows comes after.
    private var followedByChild: Set<ReportFigureRow.ID> {
        Set(zip(rows, rows.dropFirst()).filter { $0.1.style == .child }.map { $0.0.id })
    }
}

/// Rows split into sections, a group's categories under a disclosure. A statement stays open;
/// with `folds`, each section folds at six rows.
private struct ReportTableSections: View {
    var key: String
    var rows: [ReportFigureRow]
    var children: [String: [ReportFigureRow]] = [:]
    var header: String? = nil
    var aside: String? = nil
    var footer: String? = nil
    var folds = false

    var body: some View {
        let sections = reportRowSections(rows, key: key)
        ForEach(Array(sections.enumerated()), id: \.element.id) { index, section in
            Section {
                ReportTableRows(rows: section.rows, children: children, folds: folds)
            } header: {
                if index == 0, let header {
                    VStack(alignment: .leading, spacing: 8) {
                        ReportSectionHeader(title: header, aside: aside)
                        if let title = section.title { Text(title).hiddenWhileUnseen() }
                    }
                } else if let title = section.title {
                    Text(title).hiddenWhileUnseen()
                }
            } footer: {
                if index == sections.count - 1, let footer { Text(footer).hiddenWhileUnseen() }
            }
        }
    }
}

private struct ReportIncomeExpenseBody: View {
    var model: ReportIncomeExpenseModel

    @State private var pin: String?

    var body: some View {
        ReportTilesSection(tiles: model.tiles)
        Section {
            VStack(alignment: .leading, spacing: 10) {
                ReportColumnChart(model: model.chart, legend: model.legend, pin: $pin)
                PointStepper(keys: model.chart.keys, titles: model.chart.titles, pin: $pin)
            }
            .padding(.vertical, 6)
        } header: {
            ReportSectionHeader(title: String(localized: "Income and Spending by Month"))
        } footer: {
            Text(model.help).hiddenWhileUnseen()
        }
        Section {
            ReportLinesChart(model: model.rate, height: 200, pin: $pin).padding(.vertical, 6)
        } header: {
            ReportSectionHeader(title: String(localized: "Surplus Rate"), aside: String(localized: "Surplus as a share of income"))
        }
        Section {
            ReportLinesChart(model: model.cumulative, height: 200, pin: $pin).padding(.vertical, 6)
        } header: {
            ReportSectionHeader(title: String(localized: "Cumulative Surplus"), aside: String(localized: "Surplus added up"))
        }
        ReportTableSections(key: "table", rows: model.table, children: model.children, header: String(localized: "Income and Spending"),
                            aside: String(localized: "Open a group to see its categories"), folds: true)
        Section {
            ReportFigureList(rows: model.months)
        } header: {
            ReportSectionHeader(title: String(localized: "By Month"), aside: String(localized: "Budget surplus each month"))
        }
    }
}

private struct ReportIncomeBody: View {
    var model: ReportIncomeModel
    var actions: ReportActions
    /// The source picked on the ring; its row is marked with it.
    @State private var picked: String?

    var body: some View {
        ReportTilesSection(tiles: model.tiles)
        Section {
            if model.bars.isEmpty {
                ContentUnavailableView("No income", systemImage: "banknote", description: Text("No income in these months."))
            } else {
                // One source is the whole ring: the list says it all.
                if model.slices.filter({ $0.value > 0 }).count > 1 {
                    ReportDonut(slices: model.slices, centerValue: model.centerValue, centerLabel: String(localized: "Income Received"),
                                picked: picked, onPick: { picked = $0 })
                        .padding(.vertical, 8)
                        .onChange(of: model.slices) { picked = nil }
                }
                ReportFold(rows: model.bars) { row in ReportBarRowView(row: row, picked: picked.map { $0 == row.key }) }
            }
        } header: {
            ReportSectionHeader(title: String(localized: "Income by Source"))
        } footer: {
            if let help = model.chartHelp { Text(help).hiddenWhileUnseen() }
        }
        if let monthly = model.monthly {
            Section {
                VStack(alignment: .leading, spacing: 10) {
                    ReportColumnChart(model: monthly, legend: model.legend)
                }
                .padding(.vertical, 6)
            } header: {
                ReportSectionHeader(title: String(localized: "Income by Month"))
            }
        }
        Section {
            if model.sources.isEmpty { Text("No income sources in these months.").foregroundStyle(Color.secondary) }
            ReportFigureList(rows: model.sources, link: { $0.drill.map(actions.drill) })
        } header: {
            ReportSectionHeader(title: String(localized: "Sources"))
        } footer: {
            if let help = model.sourcesHelp { Text(help).hiddenWhileUnseen() }
        }
    }
}

private struct ReportCashFlowBody: View {
    var model: ReportCashFlowModel

    @State private var pin: String?

    var body: some View {
        ReportTilesSection(tiles: model.tiles)
        Section {
            VStack(alignment: .leading, spacing: 10) {
                ReportColumnChart(model: model.chart, legend: model.legend, pin: $pin)
                PointStepper(keys: model.chart.keys, titles: model.chart.titles, pin: $pin)
            }
            .padding(.vertical, 6)
        } header: {
            ReportSectionHeader(title: String(localized: "Cash Flow by Month"))
        } footer: {
            Text(model.help).hiddenWhileUnseen()
        }
        Section {
            ReportLinesChart(model: model.running, height: 200, pin: $pin).padding(.vertical, 6)
        } header: {
            ReportSectionHeader(title: String(localized: "Cumulative Net Flow"), aside: String(localized: "Net cash flow added up"))
        }
        Section {
            ReportFigureList(rows: model.months)
        } header: {
            ReportSectionHeader(title: String(localized: "By Month"), aside: String(localized: "Net cash flow each month"))
        }
    }
}

private struct ReportNetWorthBody: View {
    var model: ReportNetWorthModel
    var actions: ReportActions

    @State private var pin: String?

    var body: some View {
        // A month pinned counts only while it is among these figures' months.
        let pinned = ReportMath.validPin(pin, in: model.chart.keys)
        ReportTilesSection(tiles: model.tiles)
        Section {
            VStack(alignment: .leading, spacing: 10) {
                ReportColumnChart(model: model.chart, legend: model.legend, pin: $pin)
                PointStepper(keys: model.chart.keys, titles: model.chart.titles, pin: $pin)
            }
            .padding(.vertical, 6)
        } header: {
            ReportSectionHeader(title: String(localized: "Assets, Debts, and Net Worth"))
        }
        Section {
            VStack(alignment: .leading, spacing: 10) {
                ReportColumnChart(model: model.change, legend: model.changeLegend, height: 200, pin: $pin)
            }
            .padding(.vertical, 6)
        } header: {
            ReportSectionHeader(title: String(localized: "Monthly Change"))
        }
        Section {
            if let pinned, let rows = model.monthRows(pinned) {
                ForEach(rows.prefix(4)) { ReportFigureRowView(row: $0) }
                ReportFigureList(rows: Array(rows.dropFirst(4)))
            } else { ReportFigureList(rows: model.accounts) }
            if let scope = model.performance {
                // Its own key, as Android's inspect_from_net_worth and "From Balance sheet" below: "From %@" is a date filter.
                let origin = String(localized: "From Net Worth", comment: "Over the Performance page opened from the Net worth report: where it came from, before its months.")
                NavigationLink(value: ReportNav.performance(ReportPerformanceLink(scope: scope, pin: pinned, origin: origin))) {
                    Text("View performance")
                }
            }
            if let pinned {
                NavigationLink(value: actions.statement(pinned)) { Text("View balance sheet") }
            }
        } header: {
            ReportSectionHeader(title: String(localized: "By Account"), aside: pinTitle(pinned, keys: model.chart.keys, titles: model.chart.titles) ?? model.dates)
        }
    }
}

/// The pinned key's own title ("August 2026"), never the raw key.
private func pinTitle(_ pin: String?, keys: [String], titles: [String]) -> String? {
    guard let pin, let index = keys.firstIndex(of: pin), titles.indices.contains(index) else { return nil }
    return titles[index]
}

extension ReportMath {
    /// A pinned month or day while it is still among the chart's keys, else nothing: another range
    /// or new figures that leave it out show the whole range, and never filter to a missing point.
    static func validPin(_ pin: String?, in keys: [String]) -> String? {
        guard let pin, keys.contains(pin) else { return nil }
        return pin
    }
}

/// What a page loads by: the budget's snapshot and the times Retry was asked.
private struct ReportPageLoad: Hashable {
    var version: Int
    var attempt: Int
}

/// One month's balance sheet, from a point pinned on a report. It leaves the report's shared
/// period and filters untouched, and works its request out when it loads: an edit meanwhile
/// loads it again, with the statement on screen kept until the new one is in.
struct MonthlyStatement: View {
    let request: ReportStatementRequest
    var cache: ReportBudgetCache
    @Environment(BudgetStore.self) private var store
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var statement: ReportBalanceSheetModel?
    @State private var failure: String?
    @State private var attempt = 0
    @State private var slow = false

    var body: some View {
        let waiting = statement == nil && failure == nil
        AppList {
            if let statement { ReportBalanceSheetBody(model: statement) }
            else if let failure {
                Section {
                    Text(failure)
                    Button("Retry report") {
                        self.failure = nil
                        attempt += 1
                    }
                }
            } else if slow { Section { ProgressRow(text: nil) } }
        }
        .groupedList()
        .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: statement == nil)
        .navigationTitle("Balance Sheet")
        .inlineTitle()
        .whenSlow(waiting, $slow)
        .task(id: ReportPageLoad(version: store.version, attempt: attempt)) { await load() }
    }

    private func load() async {
        guard let budget = store.budget else { return }
        let version = store.version
        let month = request.month
        let accounts = request.accounts
        let filter: JSON = ["from": .string(month), "to": .string(month), "accountIds": JSON(accounts), "categoryIds": JSON([String]()),
                            "today": .string(Dates.today)]
        do {
            let raw = try await store.query("balanceSheet", filter)
            // Another snapshot meanwhile: its own load takes over, and this one says nothing.
            guard !Task.isCancelled, version == store.version else { return }
            let cache = cache
            let built = await Task.detached(priority: .userInitiated) {
                ReportMath.balanceSheetView(ReportMath.parseSheet(raw), cache.get(version: version, budget: budget))
            }.value
            guard !Task.isCancelled, version == store.version else { return }
            statement = built
            failure = nil
        } catch {
            guard !Task.isCancelled, version == store.version, !(error is CancellationError) else { return }
            failure = error.localizedDescription
        }
    }
}

/// Performance for the tracked accounts and months a figure counted, opened from it, with its
/// way to the report itself and its own export of exactly those accounts and months. It is
/// worked out when it opens, not with the report it came from.
struct LinkedPerformance: View {
    var link: ReportPerformanceLink
    var cache: ReportBudgetCache
    @Environment(BudgetStore.self) private var store
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var model: ReportPerformanceModel?
    @State private var loadFailure: String?
    @State private var attempt = 0
    @State private var slow = false
    @State private var file: TextFile?
    @State private var exporting = false
    /// Asks before the file leaves while amounts are hidden (AmountPrivacy).
    @State private var realValues: RealValuesRequest?
    /// An export asked for and not yet back: another tap waits for it.
    @State private var exportRunning = false
    @State private var failure: String?

    private var params: JSON {
        ["today": .string(Dates.today), "from": .string(link.scope.from), "to": .string(link.scope.to), "accountIds": JSON(link.scope.accounts)]
    }

    var body: some View {
        let waiting = model == nil && loadFailure == nil
        AppList {
            // Where these figures came from and the months they cover, with the way to the report
            // itself and the export of exactly these accounts and months.
            Section {
                NavigationLink(value: ReportNav.report("performance", group: nil)) { Text("Use report settings") }
                Button { export() } label: { Label("Export CSV", systemImage: "square.and.arrow.up") }.disabled(exportRunning)
                if let failure { Text(failure).foregroundStyle(Color.secondary) }
            } header: { ReportSectionHeader(title: link.origin, aside: model?.dates) }
            if let model {
                ReportPerformanceBody(model: model, pin: link.pin)
            } else if let loadFailure {
                Section {
                    Text(loadFailure)
                    Button("Retry report") {
                        self.loadFailure = nil
                        attempt += 1
                    }
                }
            } else if slow {
                Section { ProgressRow(text: nil) }
            }
        }
        .groupedList()
        .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: model == nil)
        .navigationTitle("Performance")
        .inlineTitle()
        .whenSlow(waiting, $slow)
        .task(id: ReportPageLoad(version: store.version, attempt: attempt)) { await load() }
        .realValuesConfirmation($realValues)
        .fileExporter(isPresented: $exporting, document: file, contentType: .commaSeparatedText, defaultFilename: "urbudget-investments.csv") {
            if case .failure(let error) = $0 { failure = error.localizedDescription }
        }
    }

    private func load() async {
        guard let budget = store.budget, !link.scope.accounts.isEmpty else { return }
        let version = store.version
        do {
            let json = try await store.query("investmentsReport", params)
            guard !Task.isCancelled, version == store.version else { return }
            let cache = cache
            let built = await Task.detached(priority: .userInitiated) {
                ReportMath.performanceView(ReportMath.parsePortfolio(json), cache.get(version: version, budget: budget), today: Dates.today)
            }.value
            guard !Task.isCancelled, version == store.version else { return }
            model = built
            loadFailure = nil
        } catch {
            guard !Task.isCancelled, version == store.version, !(error is CancellationError) else { return }
            loadFailure = error.localizedDescription
        }
    }

    /// The CSV of the budget as it is when asked, for these accounts and months.
    private func export() {
        guard !link.scope.accounts.isEmpty, !exportRunning else { return }
        let params = params
        let owner = store.pageOwner
        failure = nil
        exportRunning = true
        Task {
            defer { exportRunning = false }
            do {
                let csv = try await store.query("investmentsCsv", params)
                // Another budget opened meanwhile: this one's file isn't offered.
                guard store.pageOwner == owner else { return }
                file = TextFile(data: Data(csv.string.utf8))
                RealValuesRequest.ask(.export, into: $realValues) { exporting = true }
            } catch { failure = error.localizedDescription }
        }
    }
}

/// The arrows either side of what's pinned: back and forward a point, mirrored in Arabic as the
/// period's arrows are (only the chart itself runs left to right). Between them, the point's name,
/// which opens the list of them (or, over a day-by-day chart, lets go of it: a list of hundreds of
/// days is no help).
struct PointStepper: View {
    let keys: [String]
    let titles: [String]
    @Binding var pin: String?
    /// Whether the points are days, for VoiceOver's name for the arrows.
    var days = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let pinned = ReportMath.validPin(pin, in: keys)
        let index = pinned.flatMap { keys.firstIndex(of: $0) }
        let title = index.map { titles.indices.contains($0) ? titles[$0] : keys[$0] }
        HStack {
            Button { step(to: keys[(index ?? keys.count) - 1]) } label: {
                Image(systemName: "chevron.backward").frame(width: 44, height: 44)
            }
            .accessibilityLabel(days ? Text("Previous day") : Text("Previous month"))
            .disabled(keys.isEmpty || index == 0)
            Spacer(minLength: 4)
            if days {
                HStack(spacing: 6) {
                    label(title)
                    if pinned != nil {
                        Button { step(to: nil) } label: {
                            Image(systemName: "xmark.circle.fill").foregroundStyle(Color.secondary)
                        }
                        .accessibilityLabel("Clear")
                    }
                }
            } else {
                Menu {
                    Picker("Show", selection: Binding(get: { pinned }, set: { step(to: $0) })) {
                        Text("Whole range").tag(String?.none)
                        ForEach(keys.indices, id: \.self) { i in
                            Text(titles.indices.contains(i) ? titles[i] : keys[i]).tag(Optional(keys[i]))
                        }
                    }
                } label: {
                    HStack(spacing: 4) {
                        label(title)
                        Image(systemName: "chevron.up.chevron.down").font(.caption2.weight(.semibold))
                    }
                }
                .accessibilityLabel(title ?? String(localized: "Whole range"))
            }
            Spacer(minLength: 4)
            Button { step(to: keys[(index ?? -1) + 1]) } label: {
                Image(systemName: "chevron.forward").frame(width: 44, height: 44)
            }
            .accessibilityLabel(days ? Text("Next day") : Text("Next month"))
            .disabled(keys.isEmpty || index == keys.count - 1)
        }
        .buttonStyle(.borderless)
        // Its line runs from the row's edge like the rows around it, not from the centred title.
        .alignmentGuide(.listRowSeparatorLeading) { _ in 0 }
        // Figures that leave the pinned point out let go of it; one still among them stays.
        .onChange(of: keys) { _, keys in
            if let pin, !keys.contains(pin) { self.pin = nil }
        }
    }

    private func label(_ title: String?) -> some View {
        Text(title ?? String(localized: "Whole range"))
            .fontWeight(.semibold).monospacedDigit().lineLimit(1)
            .contentTransition(reduceMotion ? .identity : .numericText())
    }

    /// One point on: the marker moves to it and its figures follow, in one short step.
    private func step(to key: String?) {
        withAnimation(reduceMotion ? nil : .easeOut(duration: 0.16)) { pin = key }
    }
}

struct SecurityPage: View {
    var detail: SecurityDetail
    var accounts: Set<String>? = nil

    var body: some View {
        let positions = detail.positions.filter { accounts?.contains($0.key) ?? true }
        let payments = detail.payments.filter { row in
            guard let accounts else { return true }
            return row.positionAccount.map(accounts.contains) ?? false
        }
        AppList {
            Section { ForEach(detail.summary(for: accounts)) { ReportFigureRowView(row: $0) } }
            if !positions.isEmpty {
                Section {
                    ForEach(positions) { row in
                        NavigationLink(value: ReportNav.holdings(row.key)) { ReportFigureRowView(row: row) }
                    }
                } header: { ReportSectionHeader(title: String(localized: "By Account")) }
            }
            if !payments.isEmpty {
                Section {
                    ForEach(payments) { ReportFigureRowView(row: $0) }
                } header: { ReportSectionHeader(title: String(localized: "Dividends")) }
            }
        }
        .groupedList()
        .navigationTitle(detail.title)
        .inlineTitle()
    }
}

private struct ReportBalanceSheetBody: View {
    var model: ReportBalanceSheetModel
    @State private var byAccount = false

    var body: some View {
        // Net worth leads, over what is owned and what is owed.
        ReportTilesSection(tiles: model.tiles, lead: true)
        // The statement: its sections, the switch between asset classes and accounts at the top of
        // the first (Assets), the dates under its title, and what to know about it under the last.
        let sections = reportRowSections(byAccount ? model.byAccount : model.statement, key: "statement")
        ForEach(Array(sections.enumerated()), id: \.element.id) { index, section in
            Section {
                if index == 0 {
                    Picker("Show", selection: $byAccount) {
                        Text("By Asset Class").tag(false)
                        Text("By Account").tag(true)
                    }
                    .pickerStyle(.segmented)
                    .listRowSeparator(.hidden)
                }
                ForEach(Array(section.rows.enumerated()), id: \.element.id) { i, row in
                    if row.style == .group {
                        let children = Array(section.rows.dropFirst(i+1).prefix { $0.style == .child })
                        DisclosureGroup {
                            ReportFold(rows: children) { child in
                                if let key = child.security, let detail = model.securities[key] {
                                    NavigationLink(value: ReportNav.security(ReportSecurityLink(detail: detail, accounts: child.positionAccount.map { Set([$0]) }))) {
                                        ReportFigureRowView(row: child)
                                    }
                                } else { ReportLoanAwareRow(row: child) }
                            }
                        } label: {
                            VStack {
                                ReportFigureRowView(row: row)
                                if let bar = row.bar {
                                    GeometryReader { proxy in
                                        let origin = proxy.size.width * row.barOrigin
                                        let width = proxy.size.width * abs(bar)
                                        ZStack(alignment: .leading) {
                                            Rectangle().fill(Color.clear)
                                            Capsule().fill(ReportPalette.color(bar < 0 ? ReportColors.negative : row.barColor))
                                                .frame(width: width, height: 5)
                                                .offset(x: bar < 0 ? origin - width : origin)
                                            Rectangle().fill(Color.secondary).frame(width: 1)
                                                .offset(x: max(0, min(proxy.size.width - 1, origin)))
                                        }
                                    }.frame(height: 10).environment(\.layoutDirection, .leftToRight).accessibilityHidden(true)
                                }
                            }
                        }
                    } else if row.style != .child { ReportFigureRowView(row: row) }
                }
            } header: {
                if let title = section.title { ReportSectionHeader(title: title, aside: index == 0 ? model.dates : nil) }
            } footer: {
                if index == sections.count - 1 { Text(model.help).hiddenWhileUnseen() }
            }
        }
        // How the tracked investments changed, and the way to their performance.
        if let change = model.investmentChange {
            ReportFigureCardSection(card: change) {
                if let scope = model.performance {
                    NavigationLink(value: ReportNav.performance(ReportPerformanceLink(scope: scope, pin: nil, origin: String(localized: "From Balance Sheet")))) {
                        Text("View performance")
                    }
                }
            }
        }
        if let cash = model.cash { ReportFigureCardSection(card: cash) { EmptyView() } }
    }
}

/// A Balance sheet line (brief 06, from 08's open item; Wealth.tsx's "Open in register"): a loan's
/// own line opens its register, and holding it offers the loan's details and payoff, and Record
/// payment, as Accounts and the register do. Any other line is shown as it is.
private struct ReportLoanAwareRow: View {
    @Environment(BudgetStore.self) private var store
    var row: ReportFigureRow
    @State private var opening: String?
    @State private var paying = false

    /// The loan account the line is: an account's whole line ("a:" and its ID), never its margin.
    private var loanId: String? {
        guard row.key.hasPrefix("a:"), !row.key.hasSuffix(":margin"), let budget = store.budget else { return nil }
        let id = String(row.key.dropFirst(2))
        guard budget.row("accounts", id: id) != nil else { return nil }
        return AccountsKeep.shared.latest(store)?.account(id)?.loanCapable == true ? id : nil
    }

    var body: some View {
        // Which lines are loans: a tracked debt of a loan type, or one with details saved (the engine's `loanCapable`).
        content.task(id: store.version) { await AccountsKeep.shared.load(store) }
    }

    @ViewBuilder private var content: some View {
        if let id = loanId, let account = store.budget?.row("accounts", id: id) {
            let terms = LoanQuote.entry(store.budget, id)
            let owed = max(0, -(store.planningBalance(id) ?? account.long("openingBalance")))
            NavigationLink { TransactionsList(target: RegisterTarget(account: id)) } label: { ReportFigureRowView(row: row) }
                .accessibilityHint("Opens the loan's register")
                .contextMenu {
                    Button { opening = id } label: { Label("Loan details & payoff", systemImage: "percent") }
                    if store.supportsPlans && terms != nil && owed > 0 && !account.flag("archived") {
                        Button { paying = true } label: { Label("Record payment", systemImage: "banknote") }
                    }
                }
                .sheet(item: Binding(get: { opening.map { IdentifiedText(value: $0) } }, set: { opening = $0?.value })) {
                    LoanEditor(opening: $0.value, budget: store.budget)
                }
                .sheet(isPresented: $paying) {
                    if let terms { LoanPaymentSheet(account: account, terms: terms) }
                }
        } else {
            ReportFigureRowView(row: row)
        }
    }
}

/// A report's card of figures: its title with its headline figure across from it, its rows, an
/// optional last row that opens more, and its footnote.
private struct ReportFigureCardSection<Link: View>: View {
    var card: ReportFigureCard
    @ViewBuilder var link: () -> Link

    var body: some View {
        Section {
            ForEach(card.rows) { ReportFigureRowView(row: $0) }
            link()
        } header: {
            ReportSectionHeader(title: card.title, figure: card.figure, tone: card.tone)
        } footer: {
            if let footnote = card.footnote { Text(amounts: footnote).hiddenWhileUnseen() }
        }
    }
}

private struct ReportBalancesBody: View {
    var model: ReportBalancesModel
    var actions: ReportActions

    var body: some View {
        ReportTilesSection(tiles: model.tiles)
        Section {
            ReportFlowLayout(spacing: 8, lineSpacing: 8) {
                ForEach(model.chips) { chip in chipView(chip) }
            }
            .padding(.vertical, 4)
            if let chart = model.chart {
                VStack(alignment: .leading, spacing: 10) {
                    ReportLinesChart(model: chart, legend: model.legend, height: 260)
                }
                .padding(.vertical, 6)
            } else {
                Text("Choose accounts above to chart them.").foregroundStyle(Color.secondary)
            }
        } header: {
            ReportSectionHeader(title: String(localized: "Balances at the end of each month"))
        }
        Section {
            ReportFigureList(rows: model.rows)
        } header: {
            ReportSectionHeader(title: String(localized: "All accounts"))
        } footer: {
            Text("Month-end balances; lowest and highest are among those.").hiddenWhileUnseen()
        }
    }

    private func chipView(_ chip: ReportAccountChip) -> some View {
        let on = chip.slot != nil
        return Button { actions.toggleChart(chip.id) } label: {
            HStack(spacing: 7) {
                RoundedRectangle(cornerRadius: 2)
                    .fill(on ? ReportPalette.color(chip.slot) : Color.clear)
                    .overlay(RoundedRectangle(cornerRadius: 2).strokeBorder(on ? Color.clear : Color.secondary))
                    .frame(width: 10, height: 10)
                Text(chip.name).font(.subheadline.weight(.semibold)).lineLimit(1)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 7)
            .foregroundStyle(chip.enabled ? Color.primary : Color.secondary)
            .background(on ? Color.urAccent.opacity(0.14) : Color.insetBackground, in: Capsule())
        }
        .buttonStyle(.plain)
        .disabled(!chip.enabled)
        .accessibilityAddTraits(on ? .isSelected : [])
        .accessibilityHint(on ? "Takes it off the chart" : "Adds it to the chart")
    }
}

private struct ReportAgeBody: View {
    var model: ReportAgeModel

    @State private var pin: String?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ReportTilesSection(tiles: model.tiles)
        Section {
            ReportLinesChart(model: model.chart, pin: $pin).padding(.vertical, 6)
            PointStepper(keys: model.chart.keys, titles: model.chart.titles, pin: $pin)
        } header: {
            ReportSectionHeader(title: String(localized: "Cash age at the end of each month"))
        } footer: {
            Text("How long money sits in your cash accounts before you spend it: the average age of the last ten cash outflows, first in, first out, to the nearest day. Until there are ten, the missing ones count as zero days. It is an estimate when opening balances have no known dates.").hiddenWhileUnseen()
        }
        Section {
            ReportFold(rows: model.rows) { row in
                let on = pin == row.key
                ReportPinRow(on: on) {
                    withAnimation(reduceMotion ? nil : .easeOut(duration: 0.16)) { pin = on ? nil : row.key }
                } label: {
                    ReportFigureRowView(row: row)
                }
            }
        } header: {
            ReportSectionHeader(title: String(localized: "By Month"))
        }
    }
}

/// Notes under a report's figures, a paragraph each.
private struct ReportNotes: View {
    var notes: [String]

    var body: some View {
        if !notes.isEmpty {
            VStack(alignment: .leading, spacing: 6) {
                ForEach(Array(notes.enumerated()), id: \.offset) { _, note in Text(note) }
            }
        }
    }
}

/// How the investments did: their value by account under a line of the money put in (the gap is
/// the gain), each month's gain, then each account, whose row unfolds to its figures and the way
/// to its own page.
private struct ReportPerformanceBody: View {
    var model: ReportPerformanceModel

    @State private var pin: String?

    init(model: ReportPerformanceModel, pin: String? = nil) {
        self.model = model
        _pin = .init(initialValue: pin)
    }
    @State private var measure = "value"
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        // A month pinned counts only while it is among these figures' months; Value, Gain and
        // Return share it.
        let pinned = ReportMath.validPin(pin, in: model.value.keys)
        // Without a split for the pinned month there are no account rows of its own to show.
        let rows = pinned.map { model.monthRows($0) ?? [] } ?? model.accounts
        ReportTilesSection(tiles: model.tiles)
        Section {
            // Another measure is another plot, crossfaded: dollars never morph into percentages.
            Picker("Show", selection: $measure.animation(reduceMotion ? nil : .easeInOut(duration: 0.15))) {
                Text("Value").tag("value")
                Text("Gain").tag("gain")
                if model.returns != nil { Text("Return").tag("return") }
            }.pickerStyle(.segmented)
            ZStack(alignment: .topLeading) {
                Group {
                    if measure == "value" || (measure == "return" && model.returns == nil) {
                        ReportColumnChart(model: model.value, legend: model.valueLegend, pin: $pin)
                    } else if let series = measure == "gain" ? model.cumulative : model.returns {
                        VStack(alignment: .leading, spacing: 6) {
                            Text("Cumulative").font(.caption).foregroundStyle(Color.secondary)
                            ReportLinesChart(model: series, pin: $pin)
                        }
                    }
                }
                .id(measure)
                .transition(.opacity)
            }
            PointStepper(keys: model.value.keys, titles: model.value.titles, pin: $pin)
            DisclosureGroup("Monthly Gain") {
                ReportColumnChart(model: model.gain, height: 200, pin: $pin)
                if let note = model.gainNote { Text(note).font(.footnote) }
            }
        }
        Section {
            if pinned != nil && rows.isEmpty {
                Text("Nothing to show").foregroundStyle(Color.secondary)
            }
            ReportFold(rows: rows) { row in
                DisclosureGroup {
                    // The account's figures and its link read as one block on their line, as a group's categories do.
                    ForEach(pinned == nil ? model.details[row.key] ?? [] : []) { ReportFigureRowView(row: $0).listRowSeparator(.hidden) }
                    NavigationLink(value: ReportNav.holdings(row.key)) {
                        Text("Performance and holdings").foregroundStyle(Color.urAccent).padding(.leading, 20)
                            .overlay(alignment: .topLeading) { ReportGuide(last: true) }
                    }
                    .listRowSeparator(.hidden, edges: .top)
                } label: {
                    ReportFigureRowView(row: row)
                }
            }
        } header: {
            ReportSectionHeader(title: String(localized: "By Account"), aside: pinTitle(pinned, keys: model.value.keys, titles: model.value.titles) ?? model.dates)
        } footer: {
            ReportNotes(notes: model.notes).hiddenWhileUnseen()
        }
    }
}

/// What the investments are in today: a ring by kind, by account or by currency over its ranked
/// list, then the largest holdings.
private struct ReportAllocationBody: View {
    var model: ReportAllocationModel
    /// How the ring splits the holdings: "kind", "account" or "currency".
    @State private var by = "kind"
    /// The slice picked on the ring; its row is marked with it.
    @State private var pick: ReportRingPick?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let ring = by == "type" ? (model.byType ?? model.byKind) : by == "account" ? model.byAccount : by == "currency" ? model.byCurrency : model.byKind
        // Another way of splitting, or new figures, starts with nothing picked: a pick counts on
        // the slices it was made among.
        let picked = pick?.slice(on: ring.slices)
        let title = by == "type" ? String(localized: "By Security Type") : by == "account" ? String(localized: "By Account") : by == "currency" ? String(localized: "By Currency") : String(localized: "By Asset Class")
        // A row in the "Other" slice is picked with it.
        let others = Set(ring.rows.filter { $0.color == ReportColors.other }.map(\.key))
        let chosen = picked == "__other" ? others : Set([picked].compactMap { $0 })
        // A holding is in a slice by the same key the ring put it under (`ReportMath.allocationKey`).
        let matches = model.holdings.filter { row in
            guard picked != nil else { return true }
            guard let detail = model.securities[String(row.key.drop(while: { $0 != ":" }).dropFirst())] else { return false }
            if by == "account" { return detail.isHeld(in: chosen) }
            return chosen.contains(ReportMath.allocationKey(by, kind: detail.kind, instrument: detail.instrument, currency: detail.currency))
        }
        ReportTilesSection(tiles: model.tiles)
        Section {
            Picker("Show", selection: $by) {
                Text("By Asset Class").tag("kind")
                if model.byType != nil { Text("By Security Type").tag("type") }
                Text("By Account").tag("account")
                Text("By Currency").tag("currency")
            }
            .pickerStyle(.menu).onChange(of: by) { pick = nil }
            if ring.slices.count > 1 {
                ReportDonut(slices: ring.slices, centerValue: model.total, centerLabel: String(localized: "Statement Value"), picked: picked,
                            onPick: { key in choose(key.map { ReportRingPick(key: $0, among: ring.slices) }) }, clearOnTapAway: false, fixedCenter: true)
                    .padding(.vertical, 8)
            }
            ReportFold(rows: ring.rows) { row in
                let on = picked != nil && chosen.contains(row.key)
                Button { choose(picked == row.key ? nil : ReportRingPick(key: row.key, among: ring.slices)) } label: {
                    ReportBarRowView(row: row, picked: picked.map { _ in on })
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(on ? .isSelected : [])
                .listRowBackground(Color.cardBackground.overlay(Color.urAccent.opacity(on ? 0.12 : 0)))
            }
            if picked != nil {
                let subtotal = chosen.compactMap { ring.amounts[$0] }.reportSum
                LabeledContent { Text(amounts: Money.format(subtotal, currency: model.currency)) } label: { Text("Value") }
                Button { choose(nil) } label: { LabeledContent("All holdings", value: String(matches.count)) }
            }
        } header: {
            ReportSectionHeader(title: title, aside: model.asOf)
        } footer: {
            Text("Today's holdings. What was held on past days isn't kept.").hiddenWhileUnseen()
        }
        if !model.holdings.isEmpty {
            Section {
                // A part known only as an account's total (a fund-only pension) has no holdings to list.
                if matches.isEmpty { Text("Nothing to show").foregroundStyle(Color.secondary) }
                ReportFold(rows: matches) { row in
                    if let detail = model.securities[String(row.key.drop(while: { $0 != ":" }).dropFirst())] {
                        let scoped = by == "account" && picked != nil
                        NavigationLink(value: ReportNav.security(ReportSecurityLink(detail: detail, accounts: scoped ? chosen : nil))) {
                            // Its positions in the accounts picked, as one line: their sum, and whose they are.
                            if scoped {
                                ReportFigureRowView(row: positionsRow(row, detail, accounts: chosen))
                            } else { ReportFigureRowView(row: row) }
                        }
                    } else { ReportFigureRowView(row: row) }
                }
            } header: {
                ReportSectionHeader(title: String(localized: "Top Holdings"))
            } footer: {
                // What to know about these figures, as the other reports say it: under the last card.
                if model.reconciliation.isEmpty { ReportNotes(notes: model.notes).hiddenWhileUnseen() }
            }
        }
        if let summary = model.reconciliation.first {
            Section {
                DisclosureGroup {
                    ForEach(Array(model.reconciliation.dropFirst().enumerated()), id: \.offset) { _, line in
                        Text(amounts: line).font(.footnote).monospacedDigit()
                    }
                    LabeledContent { Text(amounts: model.total) } label: { Text("Statement Value") }
                } label: { Text(amounts: summary).monospacedDigit() }
            } footer: {
                ReportNotes(notes: model.notes).hiddenWhileUnseen()
            }
        } else if model.holdings.isEmpty && !model.notes.isEmpty {
            Section {} footer: { ReportNotes(notes: model.notes).hiddenWhileUnseen() }
        }
    }

    /// A slice picked or let go: the holdings under it narrow or widen in one short movement.
    private func choose(_ next: ReportRingPick?) {
        withAnimation(reduceMotion ? nil : .snappy(duration: 0.2)) { pick = next }
    }

    /// A holding's positions in the accounts picked, as one line.
    private func positionsRow(_ row: ReportFigureRow, _ detail: SecurityDetail, accounts: Set<String>) -> ReportFigureRow {
        let held = detail.positions.filter { accounts.contains($0.key) }
        guard !held.isEmpty else { return row }
        guard held.count > 1 else {
            return ReportFigureRow(key: row.key, title: detail.title, value: held.first?.value ?? row.value, subtitle: held.first?.title)
        }
        let total = held.map { detail.values[$0.key] ?? 0 }.reportSum
        return ReportFigureRow(key: row.key, title: detail.title, value: Money.format(total, currency: model.currency),
                               subtitle: ReportMath.nameList(held.map(\.title)))
    }
}

/// What the investments earned and were charged: by month as columns either side of the line,
/// each kind of income and cost, each account where several report, what each holding paid,
/// then each month.
private struct ReportInvestmentIncomeBody: View {
    var model: ReportInvestmentIncomeModel

    @State private var pin: String?

    var body: some View {
        let pinned = model.chart.flatMap { ReportMath.validPin(pin, in: $0.keys) }
        if model.reporting {
            ReportTilesSection(tiles: model.tiles)
            if let chart = model.chart {
                Section {
                    VStack(alignment: .leading, spacing: 10) {
                        ReportColumnChart(model: chart, legend: model.legend, pin: $pin)
                        PointStepper(keys: chart.keys, titles: chart.titles, pin: $pin)
                    }
                    .padding(.vertical, 6)
                } header: {
                    ReportSectionHeader(title: String(localized: "By Month"))
                }
            }
            Section {
                ReportFigureList(rows: pinned.flatMap { model.monthRows[$0] } ?? model.lines)
            } header: {
                ReportSectionHeader(title: String(localized: "Income & Fees"), aside: model.chart.flatMap { pinTitle(pinned, keys: $0.keys, titles: $0.titles) })
            } footer: {
                if let note = model.note { Text(note).hiddenWhileUnseen() }
            }
            if !model.accounts.isEmpty {
                Section {
                    ReportFigureList(rows: model.accounts)
                } header: {
                    ReportSectionHeader(title: String(localized: "By Account"))
                }
            }
            if !model.holdings.isEmpty {
                Section {
                    ReportFold(rows: model.holdings) { row in
                        if let detail = model.securities[String(row.key.drop(while: { $0 != ":" }).dropFirst())] {
                            NavigationLink(value: ReportNav.security(ReportSecurityLink(detail: detail))) { ReportFigureRowView(row: row) }
                        } else {
                            // A former payer: its row and why it opens nothing, as one row.
                            VStack(alignment: .leading, spacing: 2) {
                                ReportFigureRowView(row: row)
                                Text("Not among current holdings").font(.caption).foregroundStyle(Color.secondary)
                            }
                            .accessibilityElement(children: .combine)
                        }
                    }
                } header: {
                    ReportSectionHeader(title: String(localized: "By Holding"), aside: String(localized: "Dividends"))
                }
            }
            Section {
                ReportFigureList(rows: model.months)
            } header: {
                ReportSectionHeader(title: String(localized: "By Month"))
            }
        } else {
            Section {
                ContentUnavailableView("No income", systemImage: "banknote", description: Text(model.note ?? ""))
            }
        }
    }
}

/// The forecast's body: what's known ahead, the line with everyday spending, and what's coming up.
struct ReportForecastBody: View {
    var model: ReportForecastModel?
    /// Held from an earlier snapshot while the new one is worked out: it takes no taps.
    var stale: Bool
    /// Nothing to show yet, for long enough to say so.
    var slow = false
    var error: String?
    @Binding var ahead: Int
    var retry: () -> Void
    var editEveryday: () -> Void
    var useSuggested: () -> Void
    var editIncome: () -> Void
    /// The length and accounts of the forecast shown: when they change, its chart crosses over to
    /// the new one and its headline figures roll (`ReportTileCard`).
    @Environment(\.reportFiguresFor) private var figuresFor

    @State private var pin: String?
    /// A planned loan payment's loan whose payoff plan is open (brief 06: the plan from every report link).
    @State private var openingPlan: String?
    @Environment(BudgetStore.self) private var store
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        // A day pinned counts only while it is among this forecast's days: a shorter forecast
        // that leaves it out shows every day again, never a filter to a day no longer there.
        let pinned = model.flatMap { ReportMath.validPin(pin, in: $0.chart.keys) }
        if let model { ReportTilesSection(tiles: model.tiles).heldStill(stale && error == nil) }
        Section {
            Picker("Months ahead", selection: $ahead) {
                Text("3 months").tag(3)
                Text("6 months").tag(6)
                Text("12 months").tag(12)
            }
            .pickerStyle(.segmented)
            if let model {
                Group {
                    VStack(alignment: .leading, spacing: 10) {
                        ZStack(alignment: .topLeading) {
                            // Another length is another chart, faded over this one: its lines don't
                            // stretch from one set of days to the other.
                            ReportLinesChart(model: model.chart, legend: model.legend, height: 260, pin: $pin)
                                .id(figuresFor)
                                .transition(.opacity)
                        }
                        .animation(reduceMotion ? nil : .smooth(duration: 0.35), value: figuresFor)
                        PointStepper(keys: model.chart.keys, titles: model.chart.titles, pin: $pin, days: true)
                    }
                    .padding(.vertical, 6)
                    Button(action: editEveryday) {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text("Monthly Everyday Spending").font(.footnote).foregroundStyle(Color.secondary)
                                Text(amounts: model.everydayText).font(.headline).monospacedDigit().foregroundStyle(Color.primary)
                            }
                            Spacer()
                            if model.wholeBudget { Text("Change").fontWeight(.semibold) }
                        }
                    }
                    .disabled(!model.wholeBudget)
                    .accessibilityLabel("Everyday spending a month, \(AmountPrivacy.spoken(model.everydayText))")
                    .accessibilityHint("Changes the spending the forecast assumes")
                    if let suggestion = model.suggestion { Button(suggestion, action: useSuggested) }
                    if !model.help.isEmpty { Text(model.help).font(.footnote).foregroundStyle(Color.secondary) }
                    Button(action: editIncome) {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text("Expected Monthly Income").font(.footnote).foregroundStyle(Color.secondary)
                                Text(amounts: model.incomeText).font(.headline).monospacedDigit().foregroundStyle(Color.primary)
                            }
                            Spacer()
                            if model.wholeBudget { Text("Change").fontWeight(.semibold) }
                        }
                    }
                    .disabled(!model.wholeBudget)
                    .accessibilityLabel("Income a month, \(AmountPrivacy.spoken(model.incomeText))")
                    .accessibilityHint("Changes the income the forecast assumes, and when it comes")
                }
                .heldStill(stale && error == nil)
                // Worked out again and failed: the last forecast stays, with why under it.
                if let error {
                    FormErrorView(message: error)
                    Button("Retry forecast", action: retry)
                }
            } else if let error {
                FormErrorView(message: error)
                Button("Retry forecast", action: retry)
            } else {
                // The chart's room, kept while the forecast is worked out, so it arrives without
                // pushing what's under it; a spinner in it only once that takes a while.
                Color.clear.frame(height: 180)
                    .overlay { if slow { ProgressRow() } }
            }
        } header: {
            ReportSectionHeader(title: String(localized: "Projected Balance"))
        } footer: {
            if let model {
                Text([model.incomeHelp, model.wholeBudget ? "" : String(localized: "What you type here, expected income and targets count only when the forecast shows all budget accounts.")]
                    .filter { !$0.isEmpty }.joined(separator: " "))
                    .hiddenWhileUnseen()
            }
        }
        // Due now and not entered (B02): counted once on the first future day, never backdated into today.
        if let model, !model.dueNow.isEmpty {
            Section {
                ForEach(model.dueNow) { row in
                    HStack(spacing: 10) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(row.title).lineLimit(2)
                            Text(row.due).font(.footnote).foregroundStyle(Color.urWarning).lineLimit(1)
                            Text(row.counted).font(.footnote).foregroundStyle(Color.secondary).lineLimit(2)
                        }
                        Spacer(minLength: 8)
                        Text(amounts: row.amount).fontWeight(.medium).monospacedDigit().foregroundStyle(row.amountPositive ? Color.urPositive : Color.primary).lineLimit(1)
                    }
                    .accessibilityElement(children: .combine)
                }
            } header: {
                ReportSectionHeader(title: String(localized: "Due Now"), aside: String(localized: "Not entered yet"))
            }
            .disabled(stale)
            .opacity(stale && slow ? 0.55 : 1)
        }
        // What the balances above leave out, on the page.
        if let model, !model.missing.isEmpty {
            Section {
            } footer: {
                VStack(alignment: .leading, spacing: 6) { ForEach(model.missing, id: \.self) { Text($0) } }
            }
        }
        if let model {
            let events = model.rows.filter { row in
                guard let pinned else { return true }
                return row.key.split(separator: ":", maxSplits: 2).dropFirst().first.map(String.init) == pinned
            }
            Section {
                if events.isEmpty && pinned != nil { Text("Nothing coming up") }
                if events.isEmpty && pinned == nil {
                    ContentUnavailableView("Nothing coming up", systemImage: "calendar.badge.clock",
                                           description: Text("Nothing is scheduled or entered for later dates. Schedule your income and bills to make this forecast more exact."))
                }
                ReportFold(rows: events) { row in
                    if let loan = row.loanAccountId {
                        // A planned loan payment opens its loan's payoff plan.
                        Button { openingPlan = LoanEditor.planOf(loan) } label: { comingUp(row, opens: true).contentShape(Rectangle()) }
                            .buttonStyle(.plain)
                            .accessibilityHint("Opens the loan's payoff plan")
                    } else {
                        comingUp(row)
                    }
                }
            } header: {
                ReportSectionHeader(title: String(localized: "Coming Up"), aside: pinTitle(pinned, keys: model.chart.keys, titles: model.chart.titles) ?? model.count)
            } footer: {
                Text(amounts: model.footnote).hiddenWhileUnseen()
            }
            .disabled(stale)
            // Dimmed only once the new forecast takes a while, as the other reports' figures are:
            // one that's in at once doesn't flicker.
            .opacity(stale && slow ? 0.55 : 1)
            .sheet(item: Binding(get: { openingPlan.map { IdentifiedText(value: $0) } }, set: { openingPlan = $0?.value })) {
                LoanEditor(opening: $0.value, budget: store.budget)
            }
        }
    }

    /// A line of Coming up: what it is, when, the amount and the balance after it. Its title takes
    /// two lines ("Personal Loan · planned loan payment"); one that opens something has a chevron,
    /// as the reports' other rows that open something do.
    private func comingUp(_ row: ReportForecastRow, opens: Bool = false) -> some View {
        HStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 2) {
                Text(row.title).lineLimit(2)
                Text(amounts: row.detail).font(.footnote).foregroundStyle(Color.secondary).lineLimit(2)
                // Money already due keeps its original date; the row is dated the day it's counted on.
                if let due = row.due { Text(due).font(.footnote).foregroundStyle(Color.urWarning).lineLimit(1) }
            }
            Spacer(minLength: 8)
            VStack(alignment: .trailing, spacing: 2) {
                Text(amounts: row.amount).fontWeight(.medium).monospacedDigit().foregroundStyle(row.amountPositive ? Color.urPositive : Color.primary)
                Text(amounts: row.balance).font(.footnote).monospacedDigit().foregroundStyle(row.balanceNegative ? Color.urNegative : Color.secondary)
            }
            .lineLimit(1)
            if opens {
                Image(systemName: "chevron.forward").font(.footnote.weight(.semibold)).foregroundStyle(Color.urTertiary)
                    .accessibilityHidden(true)
            }
        }
        .accessibilityElement(children: .combine)
    }
}
