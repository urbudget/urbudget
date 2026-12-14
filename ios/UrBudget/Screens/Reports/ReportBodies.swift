import SwiftUI
import UniformTypeIdentifiers

/// A card's title over the list section, with an optional line under it.
struct ReportSectionHeader: View {
    var title: String
    var aside: String? = nil
    @Environment(\.reportUnseen) private var unseen

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).font(.headline).foregroundStyle(Color.primary)
            if let aside { Text(aside).font(.footnote).foregroundStyle(Color.secondary) }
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

/// The headline figures as their own section, on the grouped background.
struct ReportTilesSection: View {
    var tiles: [ReportTile]

    var body: some View {
        if !tiles.isEmpty {
            Section {
                ReportTilesView(tiles: tiles)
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
    var statement: @MainActor (String) async throws -> ReportBalanceSheetModel?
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
        case .trends(let model): ReportOverTimeBody(model: model, byGroup: $byGroup)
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
            if model.group == nil {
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
                            openLabel: model.group != nil || model.flat ? String(localized: "See transactions") : String(localized: "See categories"))
                .padding(.vertical, 8)
                ReportFold(rows: model.rows) { row in
                    ReportLinkRow(value: link(row.key)) {
                        ReportBarRowView(row: row, picked: picked.map { $0 == row.key || ($0 == "__other" && others.contains(row.key)) })
                    }
                }
            }
        } header: {
            ReportSectionHeader(title: model.group ?? (model.flat ? String(localized: "Spending by category") : String(localized: "Spending by group")))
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
    }

    /// A group opens its categories; a category opens its transactions.
    private func link(_ key: String) -> ReportNav? {
        guard key != "__other" else { return nil }
        guard model.group != nil || model.flat else { return .report("categories", group: key) }
        let label = model.rows.first { $0.key == key }?.label ?? key
        return actions.drill(ReportDrillTarget(title: label, dimension: "category", key: key))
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
                            Text(payee.detail).font(.footnote).monospacedDigit().foregroundStyle(Color.secondary).lineLimit(2)
                        }
                        Spacer(minLength: 8)
                        Text(payee.amountText).fontWeight(.medium).monospacedDigit().lineLimit(1)
                    }
                    .accessibilityElement(children: .combine)
                }
            }
        } header: {
            ReportSectionHeader(title: String(localized: "All payees"))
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
                        Text(item.valueText).fontWeight(.semibold).monospacedDigit().lineLimit(1)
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
    @Binding var byGroup: Bool

    @State private var pin: String?

    var body: some View {
        ReportTilesSection(tiles: model.tiles)
        Section {
            Picker("Show", selection: $byGroup) {
                Text("By group").tag(true)
                Text("Total").tag(false)
            }
            .pickerStyle(.segmented)
            VStack(alignment: .leading, spacing: 10) {
                ReportColumnChart(model: model.chart, legend: model.legend, pin: $pin)
                PointStepper(keys: model.chart.keys, titles: model.chart.titles, pin: $pin)
            }
            .padding(.vertical, 6)
        } header: {
            ReportSectionHeader(title: String(localized: "Spending by month"))
        }
        Section {
            ReportFigureList(rows: model.rows)
        } header: {
            ReportSectionHeader(title: String(localized: "Month by month"))
        }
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
            ReportSectionHeader(title: String(localized: "Spending by day"))
        }
        Section {
            ReportColumnChart(model: model.weekdays, height: 200).padding(.vertical, 6)
        } header: {
            ReportSectionHeader(title: String(localized: "By day of the week"), aside: String(localized: "Average spent"))
        }
        Section {
            if model.biggest.isEmpty { Text("No spending in these months.").foregroundStyle(Color.secondary) }
            ReportFigureList(rows: model.biggest, link: { $0.drill.map(actions.drill) })
        } header: {
            ReportSectionHeader(title: String(localized: "Biggest days"))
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
            ReportSectionHeader(title: String(localized: "Income and spending by month"))
        } footer: {
            Text(model.help).hiddenWhileUnseen()
        }
        Section {
            ReportLinesChart(model: model.rate, height: 200, pin: $pin).padding(.vertical, 6)
        } header: {
            ReportSectionHeader(title: String(localized: "Budget surplus rate"), aside: String(localized: "Surplus as a share of income"))
        }
        Section {
            ReportLinesChart(model: model.cumulative, height: 200, pin: $pin).padding(.vertical, 6)
        } header: {
            ReportSectionHeader(title: String(localized: "Cumulative budget surplus"), aside: String(localized: "Surplus added up"))
        }
        ReportTableSections(key: "table", rows: model.table, children: model.children, header: String(localized: "Income and spending"),
                            aside: String(localized: "Open a group to see its categories"), folds: true)
        Section {
            ReportFigureList(rows: model.months)
        } header: {
            ReportSectionHeader(title: String(localized: "By month"), aside: String(localized: "Budget surplus each month"))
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
                    ReportDonut(slices: model.slices, centerValue: model.centerValue, centerLabel: String(localized: "Positive sources"),
                                picked: picked, onPick: { picked = $0 })
                        .padding(.vertical, 8)
                        .onChange(of: model.slices) { picked = nil }
                }
                ReportFold(rows: model.bars) { row in ReportBarRowView(row: row, picked: picked.map { $0 == row.key }) }
            }
        } header: {
            ReportSectionHeader(title: String(localized: "Where your income comes from"))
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
                ReportSectionHeader(title: String(localized: "Income by month"))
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
            ReportSectionHeader(title: String(localized: "Money in and out by month"))
        } footer: {
            Text(model.help).hiddenWhileUnseen()
        }
        Section {
            ReportLinesChart(model: model.running, height: 200, pin: $pin).padding(.vertical, 6)
        } header: {
            ReportSectionHeader(title: String(localized: "Running total"), aside: String(localized: "Net flow added up"))
        }
        Section {
            ReportFigureList(rows: model.months)
        } header: {
            ReportSectionHeader(title: String(localized: "By month"), aside: String(localized: "Net flow each month"))
        }
    }
}

private struct ReportNetWorthBody: View {
    var model: ReportNetWorthModel
    var actions: ReportActions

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
            ReportSectionHeader(title: String(localized: "Assets, debts and net worth"))
        }
        Section {
            VStack(alignment: .leading, spacing: 10) {
                ReportColumnChart(model: model.change, legend: model.changeLegend, height: 200, pin: $pin)
            }
            .padding(.vertical, 6)
        } header: {
            ReportSectionHeader(title: String(localized: "Change each month"))
        }
        Section {
            if let pin, let rows = model.months[pin] {
                ForEach(rows.prefix(4)) { ReportFigureRowView(row: $0) }
                ReportFigureList(rows: Array(rows.dropFirst(4)))
            } else { ReportFigureList(rows: model.accounts) }
            if let performance = model.performance {
                NavigationLink {
                    LinkedPerformance(model: performance, pin: pin, origin: String(localized: "Net worth"))
                } label: { Text("View performance") }
            }
            if let pin {
                NavigationLink { MonthlyStatement(month: pin, load: actions.statement) } label: { Text("View balance sheet") }
            }
        } header: {
            ReportSectionHeader(title: String(localized: "By account"), aside: pin ?? model.dates)
        }
    }
}

/// A point drilldown leaves the report's shared period and exclusions untouched.
private struct MonthlyStatement: View {
    let month: String
    let load: @MainActor (String) async throws -> ReportBalanceSheetModel?
    @State private var statement: ReportBalanceSheetModel?
    @State private var failure: String?
    @State private var attempt = 0

    var body: some View {
        List {
            if let statement { ReportBalanceSheetBody(model: statement) }
            else if let failure {
                Text(failure)
                Button("Retry report") { attempt += 1 }
            } else { ProgressView() }
        }
        .navigationTitle("Balance sheet")
        .task(id: attempt) {
            failure = nil
            do {
                statement = try await load(month)
                if statement == nil { failure = String(localized: "None") }
            } catch {
                if !Task.isCancelled { failure = BudgetStore.readable(error) }
            }
        }
    }
}

/// Export the exact tracked accounts and range used to calculate the contribution.
private struct LinkedPerformance: View {
    var model: ReportPerformanceModel
    var pin: String? = nil
    var origin: String
    @Environment(BudgetStore.self) private var store
    @State private var file: TextFile?
    @State private var exporting = false
    @State private var failure: String?

    var body: some View {
        List {
            Section {
                NavigationLink(value: ReportNav.report("performance", group: nil)) { Text("Use report settings") }
                Button("Export CSV") { export() }
                if let failure { Text(failure).foregroundStyle(.secondary) }
            } header: { Text(origin + " · " + model.dates) }
            ReportPerformanceBody(model: model, pin: pin)
        }
        .navigationTitle("Performance")
        .fileExporter(isPresented: $exporting, document: file, contentType: .commaSeparatedText, defaultFilename: "urbudget-investments.csv") {
            if case .failure(let error) = $0 { failure = error.localizedDescription }
        }
    }

    private func export() {
        guard let start = model.value.keys.first, let end = model.value.keys.last, !model.accounts.isEmpty else { return }
        let params: JSON = ["from": .string(start), "to": .string(end), "accountIds": JSON(model.accounts.map(\.key))]
        let owner = store.pageOwner
        let version = store.version
        failure = nil
        Task {
            do {
                let csv = try await store.query("investmentsCsv", params)
                guard store.pageOwner == owner && store.version == version else { return }
                file = TextFile(data: Data(csv.string.utf8))
                exporting = true
            } catch { failure = BudgetStore.readable(error) }
        }
    }
}

private struct PointStepper: View {
    let keys: [String]
    let titles: [String]
    @Binding var pin: String?

    var body: some View {
        let index = pin.flatMap { keys.firstIndex(of: $0) }
        HStack {
            Button { pin = keys[(index ?? keys.count) - 1] } label: {
                Image(systemName: "chevron.backward").frame(width: 44, height: 44)
            }.accessibilityLabel("Previous").disabled(keys.isEmpty || index == 0)
            Spacer()
            Picker("Show", selection: $pin) {
                Text("Whole range").tag(String?.none)
                ForEach(keys.indices, id: \.self) { i in
                    Text(titles.indices.contains(i) ? titles[i] : keys[i]).tag(Optional(keys[i]))
                }
            }.labelsHidden().pickerStyle(.menu)
            Spacer()
            Button { pin = keys[(index ?? -1) + 1] } label: {
                Image(systemName: "chevron.forward").frame(width: 44, height: 44)
            }.accessibilityLabel("Next").disabled(keys.isEmpty || index == keys.count - 1)
        }.buttonStyle(.borderless)
    }
}

struct SecurityPage: View {
    var detail: SecurityDetail
    var accounts: Set<String>? = nil

    var body: some View {
        let positions = detail.positions.filter { accounts?.contains($0.key) ?? true }
        let payments = detail.payments.filter { row in
            accounts?.contains { row.key.hasPrefix($0 + ":") } ?? true
        }
        List {
            if accounts == nil {
                Section { ForEach(detail.rows) { ReportFigureRowView(row: $0) } }
            } else if let identity = detail.rows.first { Text(identity.title) }
            if !positions.isEmpty {
                Section("By account") {
                    ForEach(positions) { row in
                        NavigationLink(value: ReportNav.holdings(row.key)) { ReportFigureRowView(row: row) }
                    }
                }
            }
            if !payments.isEmpty {
                Section("Dividends") { ForEach(payments) { ReportFigureRowView(row: $0) } }
            }
        }.navigationTitle(detail.title).navigationBarTitleDisplayMode(.inline)
    }
}

private struct ReportBalanceSheetBody: View {
    var model: ReportBalanceSheetModel
    @State private var byAccount = false

    var body: some View {
        ReportTilesSection(tiles: Array(model.tiles.prefix(3)))
        Section {
            DisclosureGroup("Details") {
                ForEach(model.tiles.dropFirst(3), id: \.label) { tile in
                    LabeledContent(tile.label, value: tile.value)
                }
                Text(model.help).font(.footnote).foregroundStyle(.secondary)
            }
            Picker("Show", selection: $byAccount) {
                Text("Asset class").tag(false)
                Text("By account").tag(true)
            }.pickerStyle(.segmented)
        } header: { Text(model.dates) }
        ForEach(reportRowSections(byAccount ? model.byAccount : model.statement, key: "statement")) { section in
            Section {
                ForEach(Array(section.rows.enumerated()), id: \.element.id) { i, row in
                    if row.style == .group {
                        let children = Array(section.rows.dropFirst(i+1).prefix { $0.style == .child })
                        DisclosureGroup {
                            ReportFold(rows: children) { child in
                                if let key = child.security, let detail = model.securities[key] {
                                    NavigationLink { SecurityPage(detail: detail, accounts: child.positionAccount.map { Set([$0]) }) } label: {
                                        ReportFigureRowView(row: child)
                                    }
                                } else { ReportFigureRowView(row: child) }
                            }
                        } label: {
                            VStack {
                                ReportFigureRowView(row: row)
                                if let bar = row.bar {
                                    GeometryReader { proxy in
                                        let origin = row.diverging ? 0.5 : 0.0
                                        Capsule().fill(bar < 0 ? Color.red : Color.urAccent)
                                            .frame(width: proxy.size.width * abs(bar))
                                            .offset(x: proxy.size.width * (origin + min(bar,0)))
                                    }.frame(height: 4).accessibilityHidden(true)
                                }
                            }
                        }
                    } else if row.style == .note, let performance = model.performance {
                        DisclosureGroup("Investment change") {
                            ForEach(model.investmentRows) { ReportFigureRowView(row: $0) }
                            NavigationLink {
                                LinkedPerformance(model: performance, origin: String(localized: "From Balance sheet"))
                            } label: { Text("View performance") }
                        }
                    } else if row.style != .child { ReportFigureRowView(row: row) }
                }
            } header: { if let title = section.title { Text(title) } }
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
                Button { pin = pin == row.key ? nil : row.key } label: {
                    ReportFigureRowView(row: row).background(pin == row.key ? Color.urAccent.opacity(0.12) : .clear)
                }.buttonStyle(.plain)
            }
        } header: {
            ReportSectionHeader(title: String(localized: "By month"))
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

    @State var pin: String? = nil
    @State private var measure = "value"

    var body: some View {
        ReportTilesSection(tiles: model.tiles)
        Section {
            Picker("Show", selection: $measure) {
                Text("Value").tag("value")
                Text("Gain").tag("gain")
                Text("Return").tag("return")
            }.pickerStyle(.segmented)
            if measure == "value" {
                ReportColumnChart(model: model.value, legend: model.valueLegend, pin: $pin)
            } else if let series = measure == "gain" ? model.cumulative : model.returns {
                Text("Cumulative").font(.caption)
                ReportLinesChart(model: series, pin: $pin)
            }
            PointStepper(keys: model.value.keys, titles: model.value.titles, pin: $pin)
            DisclosureGroup("Gain each month") {
                ReportColumnChart(model: model.gain, height: 200, pin: $pin)
                if let note = model.gainNote { Text(note).font(.footnote) }
            }
        }
        Section {
            ReportFold(rows: pin.flatMap { model.monthRows[$0] } ?? model.accounts) { row in
                DisclosureGroup {
                    // The account's figures and its link read as one block on their line, as a group's categories do.
                    ForEach(pin == nil ? model.details[row.key] ?? [] : []) { ReportFigureRowView(row: $0).listRowSeparator(.hidden) }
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
            ReportSectionHeader(title: String(localized: "By account"), aside: pin ?? model.dates)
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

    var body: some View {
        let ring = by == "type" ? (model.byType ?? model.byKind) : by == "account" ? model.byAccount : by == "currency" ? model.byCurrency : model.byKind
        // Another way of splitting, or new figures, starts with nothing picked: a pick counts on
        // the slices it was made among.
        let picked = pick?.slice(on: ring.slices)
        let title = by == "type" ? String(localized: "Type") : by == "account" ? String(localized: "By account") : by == "currency" ? String(localized: "By currency") : String(localized: "By kind")
        // A row in the "Other" slice is picked with it.
        let others = Set(ring.rows.filter { $0.color == ReportColors.other }.map(\.key))
        let chosen = picked == "__other" ? others : Set([picked].compactMap { $0 })
        let matches = model.holdings.filter { row in
            guard picked != nil else { return true }
            guard let detail = model.securities[String(row.key.drop(while: { $0 != ":" }).dropFirst())] else { return false }
            if by == "account" { return detail.positions.contains { chosen.contains($0.key) } }
            return chosen.contains(by == "currency" ? detail.currency : by == "type" ? detail.instrument : detail.kind)
        }
        ReportTilesSection(tiles: model.tiles)
        Section {
            Picker("Show", selection: $by) {
                Text("By kind").tag("kind")
                Text("Type").tag("type")
                Text("By account").tag("account")
                Text("By currency").tag("currency")
            }
            .pickerStyle(.menu).onChange(of: by) { pick = nil }
            if ring.slices.count > 1 {
                ReportDonut(slices: ring.slices, centerValue: model.total, centerLabel: String(localized: "Net at statement dates"), picked: picked,
                            onPick: { key in pick = key.map { ReportRingPick(key: $0, among: ring.slices) } }, clearOnTapAway: false, fixedCenter: true)
                    .padding(.vertical, 8)
            }
            ReportFold(rows: ring.rows) { row in
                Button { pick = picked == row.key ? nil : ReportRingPick(key: row.key, among: ring.slices) } label: {
                    ReportBarRowView(row: row, picked: picked.map { _ in chosen.contains(row.key) })
                }.buttonStyle(.plain)
            }
            if picked != nil {
                Button { pick = nil } label: { LabeledContent("All holdings", value: String(matches.count)) }
            }
        } header: {
            ReportSectionHeader(title: title, aside: model.asOf)
        } footer: {
            Text("Today's holdings. What was held on past days isn't kept.").hiddenWhileUnseen()
        }
        if !model.holdings.isEmpty {
            Section {
                ReportFold(rows: matches) { row in
                    if let detail = model.securities[String(row.key.drop(while: { $0 != ":" }).dropFirst())] {
                        let scoped = by == "account" && picked != nil
                        NavigationLink { SecurityPage(detail: detail, accounts: scoped ? chosen : nil) } label: {
                            if scoped {
                                ForEach(detail.positions.filter { chosen.contains($0.key) }) { position in
                                    ReportFigureRowView(row: ReportFigureRow(key: row.key, title: detail.title, value: position.value, subtitle: position.title))
                                }
                            } else { ReportFigureRowView(row: row) }
                        }
                    } else { ReportFigureRowView(row: row) }
                }
            } header: {
                ReportSectionHeader(title: String(localized: "Largest holdings"))
            } footer: {
                ReportNotes(notes: model.notes).hiddenWhileUnseen()
            }
        }
    }
}

/// What the investments earned and were charged: by month as columns either side of the line,
/// each kind of income and cost, each account where several report, what each holding paid,
/// then each month.
private struct ReportInvestmentIncomeBody: View {
    var model: ReportInvestmentIncomeModel

    @State private var pin: String?

    var body: some View {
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
                    ReportSectionHeader(title: String(localized: "By month"))
                }
            }
            Section {
                ReportFigureList(rows: pin.flatMap { model.monthRows[$0] } ?? model.lines)
            } header: {
                ReportSectionHeader(title: String(localized: "Income and costs"), aside: pin)
            } footer: {
                if let note = model.note { Text(note).hiddenWhileUnseen() }
            }
            if !model.accounts.isEmpty {
                Section {
                    ReportFigureList(rows: model.accounts)
                } header: {
                    ReportSectionHeader(title: String(localized: "By account"))
                }
            }
            if !model.holdings.isEmpty {
                Section {
                    ReportFold(rows: model.holdings) { row in
                        if let detail = model.securities[String(row.key.drop(while: { $0 != ":" }).dropFirst())] {
                            NavigationLink { SecurityPage(detail: detail) } label: { ReportFigureRowView(row: row) }
                        } else {
                            ReportFigureRowView(row: row)
                            Text("Not among current holdings").font(.caption).foregroundStyle(.secondary)
                        }
                    }
                } header: {
                    ReportSectionHeader(title: String(localized: "By holding"), aside: String(localized: "Dividends"))
                }
            }
            Section {
                ReportFigureList(rows: model.months)
            } header: {
                ReportSectionHeader(title: String(localized: "Month by month"))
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

    var body: some View {
        if let model { ReportTilesSection(tiles: model.tiles).heldStill(stale && error == nil) }
        Section {
            Picker("Months ahead", selection: $ahead) {
                Text("3 months").tag(3)
                Text("6 months").tag(6)
                Text("12 months").tag(12)
            }
            .pickerStyle(.segmented)
            if let model {
                PointStepper(keys: model.chart.keys, titles: model.chart.titles, pin: $pin)
                Group {
                    ZStack(alignment: .topLeading) {
                        // Another length is another chart, faded over this one: its lines don't
                        // stretch from one set of days to the other.
                        ReportLinesChart(model: model.chart, legend: model.legend, height: 260, pin: $pin)
                            .id(figuresFor)
                            .transition(.opacity)
                    }
                    .animation(.smooth(duration: 0.35), value: figuresFor)
                    .padding(.vertical, 6)
                    Button(action: editEveryday) {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text("Everyday spending a month").font(.footnote).foregroundStyle(Color.secondary)
                                Text(model.everydayText).font(.headline).monospacedDigit().foregroundStyle(Color.primary)
                            }
                            Spacer()
                            if model.wholeBudget { Text("Change").fontWeight(.semibold) }
                        }
                    }
                    .disabled(!model.wholeBudget)
                    .accessibilityLabel("Everyday spending a month, \(model.everydayText)")
                    .accessibilityHint("Changes the spending the forecast assumes")
                    if let suggestion = model.suggestion { Button(suggestion, action: useSuggested) }
                    if !model.help.isEmpty { Text(model.help).font(.footnote).foregroundStyle(Color.secondary) }
                    Button(action: editIncome) {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text("Income a month").font(.footnote).foregroundStyle(Color.secondary)
                                Text(model.incomeText).font(.headline).monospacedDigit().foregroundStyle(Color.primary)
                            }
                            Spacer()
                            if model.wholeBudget { Text("Change").fontWeight(.semibold) }
                        }
                    }
                    .disabled(!model.wholeBudget)
                    .accessibilityLabel("Income a month, \(model.incomeText)")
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
            ReportSectionHeader(title: String(localized: "Balance ahead"))
        } footer: {
            if let model {
                Text([model.incomeHelp, model.wholeBudget ? "" : String(localized: "What you type here, expected income and targets count only when the forecast shows all budget accounts.")]
                    .filter { !$0.isEmpty }.joined(separator: " "))
                    .hiddenWhileUnseen()
            }
        }
        if let model {
            let events = model.rows.filter { row in
                guard let pin else { return true }
                return row.key.split(separator: ":", maxSplits: 2).dropFirst().first.map(String.init) == pin
            }
            Section {
                if events.isEmpty && pin != nil { Text("Nothing coming up") }
                if events.isEmpty && pin == nil {
                    ContentUnavailableView("Nothing coming up", systemImage: "calendar.badge.clock",
                                           description: Text("Nothing is scheduled or entered for later dates. Schedule your income and bills to make this forecast more exact."))
                }
                ReportFold(rows: events) { row in
                    HStack(spacing: 10) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(row.title).lineLimit(1)
                            Text(row.detail).font(.footnote).foregroundStyle(Color.secondary).lineLimit(2)
                        }
                        Spacer(minLength: 8)
                        VStack(alignment: .trailing, spacing: 2) {
                            Text(row.amount).fontWeight(.medium).monospacedDigit().foregroundStyle(row.amountPositive ? Color.urPositive : Color.primary)
                            Text(row.balance).font(.footnote).monospacedDigit().foregroundStyle(row.balanceNegative ? Color.urNegative : Color.secondary)
                        }
                        .lineLimit(1)
                    }
                    .accessibilityElement(children: .combine)
                }
            } header: {
                ReportSectionHeader(title: String(localized: "Coming up"), aside: pin ?? model.count)
            } footer: {
                Text(model.footnote).hiddenWhileUnseen()
            }
            .disabled(stale)
            // Dimmed only once the new forecast takes a while, as the other reports' figures are:
            // one that's in at once doesn't flicker.
            .opacity(stale && slow ? 0.55 : 1)
        }
    }
}
