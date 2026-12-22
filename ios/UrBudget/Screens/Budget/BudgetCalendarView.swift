import SwiftUI
import UIKit

// The Budget calendar (Request 73, the desktop's plan/BudgetCalendar.tsx): every category's months
// as squares, each showing a figure on its state's colour, with each month's totals under them. A
// square opens its month in the panel; held and drawn along its row, it opens several. A month at
// the top opens day by day. The category names and the months stay in view as the squares scroll.

/// The calendar's squares and totals, worked out once for a plan and what its squares show.
struct CalendarModel {
    /// A square, or a total: its figure and how it looks.
    struct Cell: Hashable {
        var text = ""
        var state = PlanState.empty
        var planned = false
        var changed = false
        var negative = false
        /// The month has something in it.
        var used = false
        /// Its target is snoozed, and the moon stands for it: there's no amount to show.
        var asleep = false
    }

    struct Row: Identifiable {
        var category: JSON
        var cells: [Cell]
        var id: String { category.text("id") }
        var name: String { category.text("name") }
    }

    struct Group: Identifiable {
        var name: String
        var cells: [Cell]
        var rows: [Row]
        var id: String { name }
    }

    struct Total: Identifiable {
        var label: String
        var cells: [Cell]
        var income = false
        var id: String { label }
    }

    var months: [String]
    var groups: [Group]
    var totals: [Total]
    /// How many categories each filter has.
    var counts: [Planner.Only: Int]
    /// The first month with anything in it, where the period starts before it.
    var began: String?
    var anyEmpty: Bool
    var anySnoozed: Bool

    /// What a square shows. A card's payment category takes money in as the card is spent on: in
    /// Spending, its Activity, as the Budget page has it.
    static func figure(_ show: Planner.Show, _ row: PlanRow, card: Bool) -> Int64 {
        switch show {
        case .available: row.available
        case .assigned: row.assigned
        case .spending: card ? row.activity : -row.activity
        case .target, .status: row.target
        }
    }

    /// A figure short enough for a square, told apart from what it was.
    static func compact(_ value: Int64, was: Int64? = nil) -> String {
        guard let was, was != value else { return ReportMath.compactMoney(Double(value)) }
        return ReportMath.compactApart(Double(value), was: Double(was))
    }

    /// `keeping`: the category being changed, which stays listed while it is, even when the change
    /// takes it out of the filter's.
    init(plan: Plan, original: Plan?, budget: JSON, show: Planner.Show, only: Planner.Only, keeping: String?) {
        months = plan.months.map(\.month)
        let before = plan.months.map { original?.month($0.month) }.map { $0?.rows.isEmpty == false ? $0 : nil }
        let listed = Set(plan.months.flatMap(\.rows.keys))
        var states: [String: [PlanState]] = [:]
        for id in listed { states[id] = plan.months.map { $0.rows[id]?.state ?? .empty } }
        let ordered = orderedGroups(budget) { !$0.flag("hidden") && listed.contains($0.text("id")) }
        func has(_ only: Planner.Only, _ id: String) -> Bool {
            switch only {
            case .all: true
            case .targets: states[id]?.contains { $0 != .none && $0 != .empty } == true
            case .attention: states[id]?.contains { $0 == .underfunded || $0 == .overspent } == true
            }
        }
        let everyone = ordered.flatMap(\.categories).map { $0.text("id") }
        counts = Dictionary(uniqueKeysWithValues: Planner.Only.allCases.map { only in (only, everyone.filter { has(only, $0) }.count) })
        let cards = Set(budget.rows("categories").filter { !$0.text("paymentAccountId").isEmpty }.map { $0.text("id") })

        groups = ordered.compactMap { group in
            let categories = group.categories.filter { has(only, $0.text("id")) || $0.text("id") == keeping }
            guard !categories.isEmpty else { return nil }
            let rows = categories.map { category in
                let id = category.text("id"), card = cards.contains(id)
                return Row(category: category, cells: plan.months.indices.map { i in
                    guard let row = plan.months[i].rows[id] else { return Cell(planned: plan.months[i].planned) }
                    let was = before[i]?.rows[id]
                    let value = Self.figure(show, row, card: card), old = was.map { Self.figure(show, $0, card: card) }
                    let moved = show == .status ? was.map { $0.available != row.available || $0.assigned != row.assigned || $0.target != row.target || $0.snoozedUntil != row.snoozedUntil } ?? false
                        : old.map { $0 != value } ?? false
                    let asleep = row.snoozedUntil != nil && (show == .status || show == .target && row.target == 0)
                    return Cell(text: show == .status || asleep ? "" : Self.compact(value, was: old), state: row.state, planned: plan.months[i].planned, changed: moved,
                                negative: row.state == .overspent, used: true, asleep: asleep)
                })
            }
            // In Spending, a group's total leaves out cards' payment categories, as the month's does.
            let counted = rows.map(\.id).filter { show != .spending || !cards.contains($0) }
            let cells = plan.months.indices.map { i -> Cell in
                let worst = rows.map { $0.cells[i].state }.min { $0.rawValue < $1.rawValue } ?? .empty
                func total(_ month: PlanMonth) -> Int64 { counted.reduce(0) { $0 + (month.rows[$1].map { Self.figure(show, $0, card: false) } ?? 0) } }
                let used = (show == .status ? rows.map(\.id) : counted).contains { plan.months[i].rows[$0] != nil }
                guard used, show != .status else { return Cell(state: worst, planned: plan.months[i].planned, used: used) }
                let value = total(plan.months[i]), old = before[i].map(total)
                return Cell(text: Self.compact(value, was: old), state: worst, planned: plan.months[i].planned, changed: old.map { $0 != value } ?? false, used: true)
            }
            return Group(name: group.name, cells: cells, rows: rows)
        }

        // Every total is over every category the plan has, whichever the filter shows, as its
        // Targets are. Spending leaves out cards' payment categories, whose Activity is money set
        // aside for the card.
        func line(_ label: String, income: Bool = false, toned: Bool = false, _ pick: (PlanMonth) -> Int64?) -> Total {
            Total(label: label, cells: plan.months.indices.map { i in
                let month = plan.months[i]
                guard !month.rows.isEmpty, let value = pick(month) else { return Cell(text: "—", planned: month.planned) }
                let old = income ? nil : before[i].flatMap(pick)
                return Cell(text: Self.compact(value, was: old), planned: month.planned, changed: old.map { $0 != value } ?? false,
                            negative: toned && value < 0, used: true)
            }, income: income)
        }
        func sum(_ month: PlanMonth, _ pick: (PlanRow) -> Int64) -> Int64 { month.rows.reduce(0) { cards.contains($1.key) ? $0 : $0 + pick($1.value) } }
        let current = plan.current
        // Unassigned: today's this month, and at a later month's end, once its income is in and its
        // targets are given what they ask, so it runs on from month to month.
        func unassigned(_ month: PlanMonth) -> Int64? { month.month >= current ? month.unassigned : nil }
        totals = [
            line(String(localized: "Targets")) { $0.targets },
            line(String(localized: "Assigned")) { month in month.rows.values.reduce(0) { $0 + $1.assigned } },
            line(String(localized: "Spending")) { sum($0) { -$0.activity } },
            line(String(localized: "Income"), income: true) { $0.income },
        ] + (plan.months.contains { unassigned($0) != nil } ? [line(String(localized: "Unassigned"), toned: true, unassigned)] : [])
        let first = plan.months.firstIndex { !$0.rows.isEmpty } ?? 0
        began = first > 0 ? plan.months[first].month : nil
        anyEmpty = groups.contains { $0.rows.contains { $0.cells.contains { !$0.used } } }
        let planMonths = plan.months
        anySnoozed = groups.contains { $0.rows.contains { row in planMonths.contains { $0.rows[row.id]?.snoozedUntil != nil } } }
    }
}

/// Keeps the last value worked out for a key, so drawing a page again doesn't work it out again.
@MainActor final class Memo<Key: Equatable, Value> {
    private var kept: (key: Key, value: Value)?

    func value(_ key: Key, _ make: () -> Value) -> Value {
        if let kept, kept.key == key { return kept.value }
        let value = make()
        kept = (key, value)
        return value
    }
}

extension PlanState {
    var color: Color {
        switch self {
        case .overspent: .urNegative
        case .underfunded: .urWarning
        case .overfunded: .urAccent
        case .funded: .urPositive
        case .snoozed: .urSnooze
        case .none, .empty: .urTertiary
        }
    }
}

/// The squares' own room: they end where a bar at the window's side begins (an iPhone Duo's clock
/// and buttons) and under the months at the top, and run on to the foot of the screen.
private struct CalendarRoom: Shape {
    func path(in rect: CGRect) -> Path { Path(CGRect(x: rect.minX, y: rect.minY, width: rect.width, height: rect.height + 4000)) }
}

struct BudgetCalendarView: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.layoutDirection) private var direction
    var planner: Planner

    private struct ModelKey: Equatable {
        var plan: UUID
        var original: UUID?
        var version: Int
        var show: Planner.Show
        var only: Planner.Only
        var keeping: String?
        var hidden: Bool
    }

    @State private var memo = Memo<ModelKey, CalendarModel>()
    @State private var viewport = CGSize.zero
    /// The squares have been put at this month once.
    @State private var placed = false
    @ScaledMetric(relativeTo: .caption) private var nameBase: CGFloat = 134
    @ScaledMetric(relativeTo: .caption) private var cellBase: CGFloat = 62
    @ScaledMetric(relativeTo: .caption) private var rowHeight: CGFloat = 46

    /// How far along the months the squares have been scrolled, kept out of what the page draws from.
    @State private var scrolled = Scrolled()

    private final class Scrolled { var x: CGFloat = 0 }

    private var nameWidth: CGFloat { min(viewport.width > 600 ? nameBase * 1.5 : nameBase, max(104, viewport.width * 0.4)) }
    /// A wide window's squares share its width where they all fit.
    private func cellWidth(_ count: Int) -> CGFloat {
        let least = planner.show == .status ? cellBase * 0.75 : cellBase
        return max(least, count > 0 ? min(least * 1.6, (viewport.width - nameWidth) / CGFloat(count)) : least)
    }

    private var keeping: String? { if case .month(let edit) = planner.panel { edit.category } else { nil } }

    var body: some View {
        VStack(spacing: 0) {
            if let plan = planner.plan, let budget = store.budget {
                let model = memo.value(ModelKey(plan: plan.stamp, original: planner.original?.stamp, version: store.version, show: planner.show, only: planner.only,
                                                keeping: keeping, hidden: AmountPrivacy.shared.hidden)) {
                    CalendarModel(plan: plan, original: planner.original, budget: budget, show: planner.show, only: planner.only, keeping: keeping)
                }
                // A phone's room goes to the squares while one is being changed under them.
                if planner.beside || planner.panel == nil {
                    PlannerChips(planner: planner, counts: model.counts, usual: !plan.usual.isEmpty).transition(.opacity)
                    Hairline()
                }
                grid(model, plan)
            } else if let problem = planner.problem {
                PlannerFailure(problem: problem) { planner.attempts += 1 }
            } else {
                Color.clear
            }
        }
        .background(Color.groupedBackground)
        .overlay(alignment: .top) { PlannerProgress(planner: planner) }
        .sensoryFeedback(.selection, trigger: planner.marking)
    }

    private func grid(_ model: CalendarModel, _ plan: Plan) -> some View {
        let cell = cellWidth(model.months.count)
        let width = nameWidth + cell * CGFloat(model.months.count)
        let editing: PlanSpan? = planner.marking ?? { if case .month(let edit) = planner.panel { edit.span } else { nil } }()
        let current = model.months.firstIndex(of: plan.current)
        return ScrollViewReader { scroller in
            ScrollView([.horizontal, .vertical]) {
                LazyVStack(alignment: .leading, spacing: 0, pinnedViews: [.sectionHeaders]) {
                    Section {
                        if model.groups.isEmpty {
                            across(Text(planner.only == .attention ? "No category is underfunded or overspent in this period." : "No category has a target in this period.")
                                .font(.subheadline).foregroundStyle(Color.secondary).frame(maxWidth: .infinity, alignment: .leading).padding(16))
                        }
                        ForEach(model.groups) { group in
                            let closed = planner.folded.contains(group.name)
                            groupRow(group, closed: closed, cell: cell, current: current)
                            if !closed {
                                ForEach(group.rows) { row in
                                    categoryRow(row, model: model, plan: plan, cell: cell, current: current, editing: editing)
                                }
                            }
                        }
                        ForEach(model.totals) { total in totalRow(total, months: model.months, plan: plan, cell: cell, current: current) }
                        across(CalendarNotes(planner: planner, model: model, plan: plan).padding(16))
                    } header: {
                        header(model.months, plan: plan, cell: cell, allClosed: !model.groups.isEmpty && model.groups.allSatisfy { planner.folded.contains($0.name) },
                               groups: model.groups.map(\.name))
                    }
                }
                .frame(width: max(width, viewport.width), alignment: .leading)
                .onGeometryChange(for: CGFloat.self) { [rtl = direction == .rightToLeft, seen = viewport.width] in
                    let content = $0.frame(in: .scrollView)
                    return rtl ? content.maxX - seen : -content.minX
                } action: { scrolled.x = $0 }
            }
            .scrollIndicators(.hidden)
            .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
            .background(Color.groupedBackground)
            .clipShape(CalendarRoom())
            .onGeometryChange(for: CGSize.self) { $0.size } action: { size in
                let first = !placed && size.width > 0
                viewport = size
                if first {
                    placed = true
                    // The period opens a month before this one, which the first look is for.
                    if let current, current > 1 { DispatchQueue.main.async { place(scroller, column: current - 1, cell: cell) } }
                } else {
                    show(scroller, model, cell)
                }
            }
            .onChange(of: planner.panel?.id) { _, _ in show(scroller, model, cell) }
            // Another period: once its months are drawn, which is after it's chosen.
            .onChange(of: model.months) { _, months in
                let current = months.firstIndex(of: planner.current) ?? 0
                DispatchQueue.main.async { place(scroller, column: max(0, current - 1), cell: cell) }
            }
        }
    }

    /// Puts a month's column first, beside the names.
    private func place(_ scroller: ScrollViewProxy, column: Int, cell: CGFloat) {
        guard viewport.width > cell else { return }
        scroller.scrollTo("column\(column)", anchor: UnitPoint(x: nameWidth / (viewport.width - cell), y: 0))
    }

    /// Brings the square being changed into view above the panel, clear of the names, moving
    /// sideways no further than it takes.
    private func show(_ scroller: ScrollViewProxy, _ model: CalendarModel, _ cell: CGFloat) {
        let row: String, from: String
        switch planner.panel {
        case .month(let edit): (row, from) = (edit.category, edit.from)
        case .income(let edit): (row, from) = (model.totals.first(where: \.income)?.id ?? "", edit.month)
        case .tool, nil: return
        }
        guard let column = model.months.firstIndex(of: from) else { return }
        let spare = nameWidth + cell * CGFloat(model.months.count) - viewport.width
        let at = CGFloat(column) * cell
        let x = min(max(scrolled.x, at + nameWidth + cell - viewport.width), at)
        let anchor = UnitPoint(x: spare > 0 ? min(max(0, x / spare), 1) : 0, y: 0.5)
        DispatchQueue.main.async {
            withAnimation(reduceMotion ? nil : .snappy(duration: 0.25)) { scroller.scrollTo(row, anchor: anchor) }
        }
    }

    // MARK: Rows

    /// A row's name, which stays at the start as its squares go by under it.
    private func pinned<Content: View>(_ ground: Color, @ViewBuilder _ content: () -> Content) -> some View {
        content()
            .frame(width: nameWidth, alignment: .leading)
            .frame(maxHeight: .infinity)
            .background(ground)
            .overlay(alignment: .trailing) { Rectangle().fill(Color.rowSeparator).frame(width: 0.5) }
            .staysAtStart()
            .zIndex(1)
    }

    /// Something across the window's width, under the squares, that doesn't go sideways with them.
    private func across<Content: View>(_ content: Content) -> some View {
        content.frame(width: viewport.width, alignment: .leading).background(Color.groupedBackground).staysAtStart()
    }

    private func header(_ months: [String], plan: Plan, cell: CGFloat, allClosed: Bool, groups: [String]) -> some View {
        HStack(spacing: 0) {
            pinned(Color.cardBackground) {
                Button {
                    withAnimation(.snappy(duration: 0.25)) { planner.folded = allClosed ? [] : Set(groups) }
                } label: {
                    Label(allClosed ? "Expand all" : "Collapse all", systemImage: allClosed ? "chevron.down.2" : "chevron.up.2")
                        .labelStyle(.iconOnly).font(.footnote.weight(.semibold))
                        .frame(width: 44, height: 40).contentShape(Rectangle())
                }
                .buttonStyle(.plain).foregroundStyle(Color.urAccent)
                .disabled(groups.isEmpty)
            }
            ForEach(Array(months.enumerated()), id: \.element) { index, month in
                let now = month == plan.current, open = month == planner.days
                Button { planner.show(days: month) } label: {
                    VStack(spacing: 0) {
                        Text(Dates.shortMonthName(month)).font(.caption.weight(now || open ? .bold : .semibold))
                        Text(String(Dates.year(month))).font(.caption2).foregroundStyle(now || open ? Color.urAccent : Color.secondary)
                    }
                    .lineLimit(1).minimumScaleFactor(0.7)
                    .foregroundStyle(now || open ? Color.urAccent : Color.primary)
                    .frame(width: cell, height: 40)
                    .background(open ? Color.urAccent.opacity(0.16) : now ? Color.urAccent.opacity(0.08) : .clear)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(Text("Show \(Dates.monthLabel(month)) day by day"))
                .accessibilityAddTraits(open ? .isSelected : [])
                .id("column\(index)")
            }
        }
        .frame(minHeight: 40)
        .background(Color.cardBackground)
        .overlay(alignment: .bottom) { Rectangle().fill(Color.rowSeparator).frame(height: 0.5) }
    }

    private func groupRow(_ group: CalendarModel.Group, closed: Bool, cell: CGFloat, current: Int?) -> some View {
        HStack(spacing: 0) {
            pinned(Color.urBand) {
                Button {
                    withAnimation(.snappy(duration: 0.25)) { if planner.folded.remove(group.name) == nil { planner.folded.insert(group.name) } }
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: "chevron.down").font(.caption2.weight(.bold)).foregroundStyle(Color.secondary).rotationEffect(.degrees(closed ? -90 : 0))
                            .flipsForRightToLeftLayoutDirection(true)
                        Text(group.name).font(.caption.weight(.bold)).lineLimit(2).multilineTextAlignment(.leading).minimumScaleFactor(0.8)
                    }
                    .padding(.leading, 10).padding(.trailing, 4)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityValue(closed ? Text("Collapsed") : Text("Expanded"))
            }
            PlanCells(cells: group.cells, kind: planner.show == .status ? .bars : .totals, cell: cell, current: current)
                .accessibilityHidden(true)
        }
        .frame(height: max(34, rowHeight * 0.85))
        .background(Color.urBand)
    }

    private func categoryRow(_ row: CalendarModel.Row, model: CalendarModel, plan: Plan, cell: CGFloat, current: Int?, editing: PlanSpan?) -> some View {
        let mine = editing?.category == row.id ? editing : nil
        let marked = mine.flatMap { span in
            let within = model.months.indices.filter { span.contains(row.id, model.months[$0]) }
            return within.first.flatMap { first in within.last.map { first...$0 } }
        }
        let opens = Plan.has(row.category)
        return HStack(spacing: 0) {
            pinned(Color.cardBackground) {
                Button { if opens { planner.open(page: row.id) } } label: {
                    HStack(spacing: 2) {
                        Text(row.name).font(.footnote).lineLimit(2).multilineTextAlignment(.leading).foregroundStyle(Color.primary)
                            .minimumScaleFactor(0.85)
                        if opens { Image(systemName: "chevron.forward").font(.system(size: 9, weight: .bold)).foregroundStyle(Color.urTertiary) }
                    }
                    .padding(.leading, 12).padding(.trailing, 4)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .allowsHitTesting(opens)
                .accessibilityHint(opens ? Text("Open its plan") : Text(verbatim: ""))
                .accessibilityRemoveTraits(opens ? [] : .isButton)
            }
            PlanCells(cells: row.cells, kind: planner.show == .status ? .states : .figures, cell: cell, current: current, marked: marked,
                      dimmed: editing != nil)
                .overlay {
                    CalendarTouch(cell: cell, count: model.months.count, onTap: { i in
                        guard row.cells[i].used else { return }
                        planner.open(row.category, from: model.months[i], through: model.months[i])
                    }, onHold: { from, to, done in hold(row, model.months, plan, from: from, to: to, done: done) })
                }
                .accessibilityChildren {
                    HStack(spacing: 0) {
                        ForEach(Array(model.months.enumerated()), id: \.element) { index, month in
                            Button(words(row, month, plan)) { planner.open(row.category, from: month, through: month) }.disabled(!row.cells[index].used)
                        }
                    }
                }
        }
        .frame(height: rowHeight)
        .background(Color.cardBackground)
        .overlay(alignment: .bottom) { Rectangle().fill(Color.rowSeparator.opacity(0.6)).frame(height: 0.5) }
    }

    private func totalRow(_ total: CalendarModel.Total, months: [String], plan: Plan, cell: CGFloat, current: Int?) -> some View {
        let editable = total.income ? months.indices.filter { months[$0] >= plan.current && total.cells[$0].planned || months[$0] == plan.current } : []
        let lit: ClosedRange<Int>? = {
            guard total.income, case .income(let edit) = planner.panel, let at = months.firstIndex(of: edit.month) else { return nil }
            return at...at
        }()
        return HStack(spacing: 0) {
            pinned(Color.groupedBackground) {
                Text(total.label).font(.caption.weight(.semibold)).foregroundStyle(Color.secondary).lineLimit(2)
                    .padding(.leading, 12).padding(.trailing, 6)
            }
            PlanCells(cells: total.cells, kind: .totals, cell: cell, current: current, marked: lit, tappable: Set(editable))
                .overlay {
                    if total.income {
                        CalendarTouch(cell: cell, count: months.count, onTap: { i in if editable.contains(i) { planner.openIncome(months[i]) } })
                    }
                }
                .accessibilityChildren {
                    HStack(spacing: 0) {
                        ForEach(Array(months.enumerated()), id: \.element) { index, month in
                            let text = "\(total.label), \(Dates.monthLabel(month)): \(AmountPrivacy.spoken(total.cells[index].text))"
                            if editable.contains(index) { Button(text) { planner.openIncome(month) } } else { Text(text) }
                        }
                    }
                }
        }
        .frame(height: max(32, rowHeight * 0.8))
        .background(Color.groupedBackground)
    }

    /// Several later months of a target that adds up, marked as a held finger goes along them.
    private func hold(_ row: CalendarModel.Row, _ months: [String], _ plan: Plan, from: Int, to: Int, done: Bool) {
        guard months[from] > plan.current, TargetChanges.ordinary(row.category) else {
            if done { planner.marking = nil }
            return
        }
        let ends = [from, to].map { max($0, months.firstIndex { $0 > plan.current } ?? $0) }
        let span = PlanSpan(category: row.id, from: months[ends.min()!], through: months[ends.max()!])
        if done {
            planner.marking = nil
            planner.open(row.category, from: span.from, through: span.through)
        } else if planner.marking != span {
            planner.marking = span
        }
    }

    /// A square for VoiceOver: its category, month, state and figures.
    private func words(_ row: CalendarModel.Row, _ month: String, _ plan: Plan) -> String {
        let label = Dates.monthLabel(month)
        guard let m = plan.month(month), let figures = m.rows[row.id] else { return String(localized: "\(row.name), \(label): \(PlanState.empty.words(planned: false)).") }
        let currency = store.currency
        func say(_ cents: Int64) -> String { AmountPrivacy.spoken(money(cents, currency)) }
        let state = figures.state.words(planned: m.planned)
        if !row.category.text("paymentAccountId").isEmpty {
            return String(localized: "\(row.name), \(label): \(state). Target \(say(figures.target)), assigned \(say(figures.assigned)), activity \(say(figures.activity)), Available \(say(figures.available)).")
        }
        return String(localized: "\(row.name), \(label): \(state). Target \(say(figures.target)), assigned \(say(figures.assigned)), spending \(say(-figures.activity)), Available \(say(figures.available)).")
    }
}

/// A row's squares or totals, drawn in one piece: a grid of a hundred categories by three years
/// scrolls as smoothly as a short one. A figure that changes fades into the new one.
private struct PlanCells: View, Equatable {
    enum Kind { case figures, states, totals, bars }

    var cells: [CalendarModel.Cell]
    var kind: Kind
    var cell: CGFloat
    var current: Int?
    /// The squares being changed.
    var marked: ClosedRange<Int>?
    /// Something's being changed elsewhere: the rest steps back.
    var dimmed = false
    /// The totals that open something.
    var tappable: Set<Int> = []
    @Environment(\.layoutDirection) private var direction

    nonisolated static func == (a: PlanCells, b: PlanCells) -> Bool {
        a.cells == b.cells && a.kind == b.kind && a.cell == b.cell && a.current == b.current && a.marked == b.marked && a.dimmed == b.dimmed && a.tappable == b.tappable
    }

    var body: some View {
        ZStack {
            Canvas { context, size in draw(context, size) }
                .id(cells)
                .transition(.opacity)
        }
        .frame(width: cell * CGFloat(cells.count))
        .frame(maxHeight: .infinity)
        .animation(.easeOut(duration: 0.22), value: cells)
    }

    private func draw(_ context: GraphicsContext, _ size: CGSize) {
        let rtl = direction == .rightToLeft
        for (index, square) in cells.enumerated() {
            let x = rtl ? size.width - CGFloat(index + 1) * cell : CGFloat(index) * cell
            let column = CGRect(x: x, y: 0, width: cell, height: size.height)
            if index == current { context.fill(Path(column), with: .color(.urAccent.opacity(0.07))) }
            switch kind {
            case .figures, .states: self.square(context, column.insetBy(dx: 2.5, dy: 3), square, at: index, rtl: rtl)
            case .bars:
                guard square.used else { continue }
                let bar = CGRect(x: column.minX + 4, y: column.midY - 2.5, width: column.width - 8, height: 5)
                context.fill(Path(roundedRect: bar, cornerRadius: 2.5), with: .color(square.state.color.opacity(square.planned ? 0.45 : 1)))
            case .totals:
                guard !square.text.isEmpty else { continue }
                let box = column.insetBy(dx: 2.5, dy: 3)
                if tappable.contains(index) { context.fill(Path(roundedRect: box, cornerRadius: 6), with: .color(.urAccent.opacity(0.1))) }
                if marked?.contains(index) == true { context.stroke(Path(roundedRect: box, cornerRadius: 6), with: .color(.primary), lineWidth: 2) }
                figure(context, box, square, weight: .semibold,
                       color: square.negative ? .urNegative : tappable.contains(index) ? .urAccent : square.planned ? .secondary : .primary)
                if square.changed { flag(context, box, rtl: rtl) }
            }
        }
    }

    private func square(_ context: GraphicsContext, _ box: CGRect, _ square: CalendarModel.Cell, at index: Int, rtl: Bool) {
        var context = context
        let shape = Path(roundedRect: box, cornerRadius: 7)
        let lit = marked?.contains(index) == true
        if dimmed && !lit { context.opacity = 0.6 }
        guard square.used else {
            context.stroke(Path(roundedRect: box.insetBy(dx: 0.5, dy: 0.5), cornerRadius: 7), with: .color(.urTertiary.opacity(0.5)),
                           style: StrokeStyle(lineWidth: 1, dash: [3, 3]))
            return
        }
        let color = square.state.color
        if kind == .states {
            context.fill(shape, with: .color(color.opacity(square.planned ? 0.38 : square.state == .none ? 0.6 : 1)))
        } else {
            context.fill(shape, with: .color(square.state == .none ? .urZero.opacity(square.planned ? 0.6 : 1) : color.opacity(square.planned ? 0.09 : 0.17)))
            // The state's colour as an edge on a tint of it, quiet enough to read the figure on.
            var edge = context
            edge.clip(to: shape)
            edge.fill(Path(CGRect(x: rtl ? box.maxX - 3 : box.minX, y: box.minY, width: 3, height: box.height)), with: .color(color.opacity(square.planned ? 0.55 : 1)))
        }
        if square.planned { hatch(context, shape, box, kind == .states ? .white.opacity(0.35) : color.opacity(square.state == .none ? 0.16 : 0.13)) }
        if square.asleep {
            let full = kind == .states && !square.planned
            let moon = context.resolve(Text(Image(systemName: "moon.zzz.fill")).font(.caption.weight(.semibold)).foregroundStyle(full ? Color.urOnSolid : .urSnooze))
            context.draw(moon, at: CGPoint(x: box.midX, y: box.midY), anchor: .center)
        } else if kind == .figures {
            figure(context, box, square, weight: square.negative ? .bold : .medium, color: square.negative ? .urNegative : .primary)
        }
        if square.changed { flag(context, box, rtl: rtl) }
        if lit { context.stroke(Path(roundedRect: box, cornerRadius: 7), with: .color(.primary), lineWidth: 2) }
    }

    /// Fine lines across a planned month's square, as the desktop's are.
    private func hatch(_ context: GraphicsContext, _ shape: Path, _ box: CGRect, _ color: Color) {
        var lines = Path()
        var x = box.minX - box.height
        while x < box.maxX {
            lines.move(to: CGPoint(x: x, y: box.maxY))
            lines.addLine(to: CGPoint(x: x + box.height, y: box.minY))
            x += 6
        }
        var inside = context
        inside.clip(to: shape)
        inside.stroke(lines, with: .color(color), lineWidth: 1)
    }

    private func figure(_ context: GraphicsContext, _ box: CGRect, _ square: CalendarModel.Cell, weight: Font.Weight, color: Color) {
        var text = context.resolve(Text(verbatim: square.text).font(.caption.weight(weight)).monospacedDigit().foregroundStyle(color))
        // Centred in what the state's edge leaves: it stands where a line begins.
        let room = box.width - 10
        var size = text.measure(in: CGSize(width: 1000, height: box.height))
        if size.width > room {
            text = context.resolve(Text(verbatim: square.text).font(.caption2.weight(weight)).monospacedDigit().foregroundStyle(color))
            size = text.measure(in: CGSize(width: 1000, height: box.height))
        }
        var fitted = context
        let scale = min(1, room / max(1, size.width))
        fitted.translateBy(x: box.midX + (direction == .rightToLeft ? -1.5 : 1.5), y: box.midY)
        fitted.scaleBy(x: scale, y: scale)
        fitted.draw(text, at: .zero, anchor: .center)
    }

    /// The mark of a change not applied yet, in the corner.
    private func flag(_ context: GraphicsContext, _ box: CGRect, rtl: Bool) {
        var corner = Path()
        let x = rtl ? box.minX : box.maxX, inward: CGFloat = rtl ? 9 : -9
        corner.move(to: CGPoint(x: x, y: box.minY))
        corner.addLine(to: CGPoint(x: x + inward, y: box.minY))
        corner.addLine(to: CGPoint(x: x, y: box.minY + 9))
        corner.closeSubpath()
        var inside = context
        inside.clip(to: Path(roundedRect: box, cornerRadius: 7))
        inside.fill(corner, with: .color(.urAccent))
    }
}

/// Taps on a row's squares, and a finger held and drawn along them. The scroll keeps every other
/// drag: once a finger has been held still, the row has it.
private struct CalendarTouch: UIViewRepresentable {
    var cell: CGFloat
    var count: Int
    var onTap: (Int) -> Void
    /// The square it was held on, the one it's over, and whether it's been let go.
    var onHold: ((_ from: Int, _ to: Int, _ done: Bool) -> Void)?
    @Environment(\.layoutDirection) private var direction

    func makeUIView(context: Context) -> UIView {
        let view = UIView()
        view.backgroundColor = .clear
        view.addGestureRecognizer(UITapGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.tapped(_:))))
        if onHold != nil {
            let hold = UILongPressGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.held(_:)))
            hold.minimumPressDuration = 0.3
            view.addGestureRecognizer(hold)
        }
        return view
    }

    func updateUIView(_ view: UIView, context: Context) {
        context.coordinator.parent = self
        context.coordinator.rtl = direction == .rightToLeft
    }

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    @MainActor final class Coordinator: NSObject {
        var parent: CalendarTouch
        var rtl = false
        private var from: Int?

        init(_ parent: CalendarTouch) { self.parent = parent }

        private func index(_ recognizer: UIGestureRecognizer) -> Int {
            let width = parent.cell * CGFloat(parent.count)
            let x = recognizer.location(in: recognizer.view).x
            return min(max(0, Int((rtl ? width - x : x) / max(1, parent.cell))), parent.count - 1)
        }

        @objc func tapped(_ tap: UITapGestureRecognizer) { if parent.count > 0 { parent.onTap(index(tap)) } }

        @objc func held(_ hold: UILongPressGestureRecognizer) {
            guard parent.count > 0 else { return }
            switch hold.state {
            case .began:
                from = index(hold)
                parent.onHold?(from!, from!, false)
            case .changed: if let from { parent.onHold?(from, index(hold), false) }
            case .ended: if let from { parent.onHold?(from, index(hold), true) }
            default: break
            }
        }
    }
}

private extension View {
    /// Keeps to the start of a scroll view as the rest goes sideways under it.
    func staysAtStart() -> some View { modifier(StaysAtStart()) }
}

private struct StaysAtStart: ViewModifier {
    @Environment(\.layoutDirection) private var direction

    func body(content: Content) -> some View {
        let rtl = direction == .rightToLeft
        content.visualEffect { content, proxy in
            let seen = proxy.bounds(of: .scrollView(axis: .horizontal)) ?? .zero
            // Right to left, an offset goes the other way while what's seen is still measured from the left.
            return content.offset(x: max(0, rtl ? proxy.size.width - seen.maxX : seen.minX))
        }
    }
}

/// What the calendar shows, a tap away: its period, what each square shows, which categories, and
/// how later months spend.
private struct PlannerChips: View {
    @Bindable var planner: Planner
    var counts: [Planner.Only: Int]
    var usual: Bool
    /// The filters this period has offered: one stays, at 0, once its last category is covered.
    @State private var offered: Set<Planner.Only> = [.all]

    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 8) {
                PeriodChip(planner: planner)
                chip("Show in each square", "square.grid.3x3", planner.show.words) {
                    Picker("Show in each square", selection: $planner.show) { ForEach(Planner.Show.allCases) { Text($0.words).tag($0) } }
                }
                chip("Show categories", "line.3.horizontal.decrease", filterWords(planner.only)) {
                    Picker("Show categories", selection: $planner.only) {
                        ForEach(Planner.Only.allCases.filter { $0 == .all || $0 == planner.only || counts[$0] ?? 0 > 0 || offered.contains($0) }) {
                            Text(filterWords($0)).tag($0)
                        }
                    }
                }
                if usual || planner.spending == "usual" { SpendingChip(planner: planner) }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
        }
        .scrollIndicators(.hidden)
        .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
        // They end where the calendar does: beside it can be the clock (iPhone Duo) or a camera.
        .clipped()
        .onChange(of: counts, initial: true) { _, counts in offered.formUnion(counts.filter { $0.value > 0 }.keys) }
        .onChange(of: planner.period) { _, _ in offered = [.all] }
    }

    private func filterWords(_ only: Planner.Only) -> String { "\(only.words) \(counts[only] ?? 0)" }

    private func chip<Content: View>(_ label: LocalizedStringKey, _ symbol: String, _ value: String, @ViewBuilder _ content: () -> Content) -> some View {
        Menu { content() } label: { PlannerChipLabel(symbol: symbol, text: value) }
            .accessibilityLabel(Text(label))
            .accessibilityValue(value)
    }
}

struct PlannerChipLabel: View {
    var symbol: String
    var text: String

    var body: some View {
        HStack(spacing: 5) {
            Image(systemName: symbol).font(.caption.weight(.semibold)).foregroundStyle(Color.urAccent)
            Text(text).font(.subheadline.weight(.medium)).foregroundStyle(Color.primary)
            Image(systemName: "chevron.down").font(.system(size: 9, weight: .bold)).foregroundStyle(Color.secondary)
        }
        .lineLimit(1)
        .padding(.horizontal, 12)
        .frame(minHeight: 34)
        .background(Color.cardBackground, in: Capsule())
        .overlay(Capsule().strokeBorder(Color.rowSeparator.opacity(0.7), lineWidth: 0.5))
        .contentShape(Capsule())
    }
}

/// How later months count everyday spending, for the calendar and every plan page.
struct SpendingChip: View {
    @Bindable var planner: Planner

    var body: some View {
        Menu {
            Picker("Plan everyday spending", selection: $planner.spending) {
                Text("As targets ask").tag("targets")
                Text("As recent months went").tag("usual")
            }
            .pickerStyle(.inline)
        } label: {
            PlannerChipLabel(symbol: "cart", text: planner.spending == "usual" ? String(localized: "As recent months went") : String(localized: "As targets ask"))
        }
        .accessibilityLabel(Text("Plan everyday spending"))
        .accessibilityValue(planner.spending == "usual" ? Text("As recent months went") : Text("As targets ask"))
    }
}

/// The months the plan covers: the periods offered, and any two months.
struct PeriodChip: View {
    @Bindable var planner: Planner
    @State private var choosing = false

    var body: some View {
        let period = planner.period
        Button { choosing = true } label: {
            PlannerChipLabel(symbol: "calendar", text: period.preset?.words ?? Plan.span(period.from, period.to))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text("Period"))
        .accessibilityValue(period.preset?.words ?? Plan.span(period.from, period.to))
        .sheet(isPresented: $choosing) {
            NavigationStack {
                CompactForm {
                    Section {
                        ForEach(PlanPeriod.Preset.allCases, id: \.self) { preset in
                            Button {
                                planner.period = PlanPeriod(preset, current: planner.current, start: planner.start)
                                choosing = false
                            } label: {
                                HStack {
                                    Text(preset.words).foregroundStyle(Color.primary)
                                    Spacer()
                                    if period.preset == preset { Image(systemName: "checkmark").fontWeight(.semibold).foregroundStyle(Color.urAccent) }
                                }
                            }
                            .accessibilityAddTraits(period.preset == preset ? .isSelected : [])
                        }
                    }
                    Section {
                        MonthRow(title: String(localized: "From"), month: Binding(get: { planner.period.from }, set: { planner.period.move(from: $0) }))
                        MonthRow(title: String(localized: "Through"), month: Binding(get: { planner.period.to }, set: { planner.period.move(to: $0) }))
                    }
                }
                .navigationTitle("Period")
                .inlineTitle()
                .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { choosing = false } } }
            }
            .sheetDetents([.medium, .large])
        }
    }
}

/// Under the squares: what they show, how to use them, and one colour for each state.
private struct CalendarNotes: View {
    var planner: Planner
    var model: CalendarModel
    var plan: Plan

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            ReportFlowLayout(spacing: 14, lineSpacing: 8) {
                // Snoozed is named only where a month is.
                ForEach([PlanState.funded, .underfunded, .overspent, .overfunded] + (model.anySnoozed ? [.snoozed] : []) + [.none], id: \.self) { state in
                    key(RoundedRectangle(cornerRadius: 3).fill(state.color.opacity(state == .none ? 0.6 : 1)), state.words(planned: false))
                }
                if model.anyEmpty {
                    key(RoundedRectangle(cornerRadius: 3).strokeBorder(Color.urTertiary, style: StrokeStyle(lineWidth: 1, dash: [2, 2])), String(localized: "Not in the budget yet"))
                }
                key(RoundedRectangle(cornerRadius: 3).fill(Color.urTertiary.opacity(0.35)).overlay { HatchKey() }, String(localized: "Later months: planned from the targets"))
                if planner.original != nil { key(ChangedKey(), String(localized: "Changed, not applied yet")) }
            }
            .accessibilityHidden(true)
            Text(planner.show.sentence)
            Text("Tap a square to see its month, change its target or snooze it. Tap a month at the top to see it day by day.")
            if let began = model.began { Text("Your budget starts in \(Dates.monthLabel(began)), so the months before it are empty.") }
            if plan.expectedIncome == nil, plan.incomeChanges.isEmpty { Text("Tap this month's Income to add what you expect to earn each month.") }
        }
        .font(.footnote)
        .foregroundStyle(Color.secondary)
        .fixedSize(horizontal: false, vertical: true)
    }

    private func key<Swatch: View>(_ swatch: Swatch, _ words: String) -> some View {
        HStack(spacing: 6) {
            swatch.frame(width: 14, height: 12)
            Text(words).font(.caption)
        }
    }
}

private struct HatchKey: View {
    var body: some View {
        Canvas { context, size in
            var lines = Path()
            var x = -size.height
            while x < size.width { lines.move(to: CGPoint(x: x, y: size.height)); lines.addLine(to: CGPoint(x: x + size.height, y: 0)); x += 4 }
            context.stroke(lines, with: .color(.secondary.opacity(0.6)), lineWidth: 1)
        }
        .clipShape(RoundedRectangle(cornerRadius: 3))
    }
}

/// A square with the mark of a change not applied yet.
struct ChangedKey: View {
    var body: some View {
        RoundedRectangle(cornerRadius: 3).strokeBorder(Color.urTertiary, lineWidth: 1)
            .overlay(alignment: .topTrailing) { ChangedMark(size: 8) }
            .clipShape(RoundedRectangle(cornerRadius: 3))
    }
}

struct ChangedMark: View {
    var size: CGFloat = 10

    var body: some View {
        Path { path in
            path.move(to: .zero)
            path.addLine(to: CGPoint(x: size, y: 0))
            path.addLine(to: CGPoint(x: size, y: size))
            path.closeSubpath()
        }
        .fill(Color.urAccent)
        .frame(width: size, height: size)
        .flipsForRightToLeftLayoutDirection(true)
        .accessibilityHidden(true)
    }
}

/// The line along the top while a plan that shows is being worked out again, and a spinner while
/// there's none yet: only once that has lasted a moment.
struct PlannerProgress: View {
    var planner: Planner

    var body: some View {
        Color.clear
            .pageProgress(updating: planner.slow && planner.plan != nil, starting: planner.slow && planner.plan == nil && planner.problem == nil)
            .allowsHitTesting(false)
    }
}

/// The plan couldn't be read: why, and trying again.
struct PlannerFailure: View {
    var problem: String
    var retry: () -> Void

    var body: some View {
        VStack(spacing: 12) {
            Text(problem).font(.subheadline).foregroundStyle(Color.secondary).multilineTextAlignment(.center)
            Button("Try again", action: retry).buttonStyle(.bordered)
        }
        .padding(24)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}
