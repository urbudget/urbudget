import SwiftUI

// A category's plan (Request 72, the desktop's plan/CategoryPlan.tsx): its months over the
// period, later ones planned from its target. Beside the grid every change made here is a draft
// first: the page shows the plan with it, against the saved plan, until Apply saves them all. On a
// phone it opens on its year as bars, a tap or a slide from changing a month or several, and each
// change is saved at once.

struct CategoryPlanView: View {
    @Environment(BudgetStore.self) private var store
    @Bindable var planner: Planner
    var categoryId: String
    var editTarget: (String) -> Void
    @State private var treatment = Loaded<JSON>()
    @State private var width: CGFloat = 0
    /// The months a finger is sliding over in a phone's bars.
    @State private var marking: ClosedRange<Int>?

    /// Its months' figures added up: what later months set aside and spend, where Available is
    /// lowest, and where it ends.
    private struct Figures {
        var assigned: Int64 = 0
        var spending: Int64 = 0
        var activity: Int64 = 0
        var lowest: (month: String, available: Int64)?
        var end: Int64 = 0

        init(_ plan: Plan, _ id: String) {
            for month in plan.months where month.planned {
                guard let row = month.rows[id] else { continue }
                assigned += row.assigned
                spending -= row.activity
                activity += row.activity
                if lowest.map({ row.available < $0.available }) ?? true { lowest = (month.month, row.available) }
            }
            end = plan.months.last { $0.rows[id] != nil }?.rows[id]?.available ?? 0
        }
    }

    var body: some View {
        let category = store.budget?.row("categories", id: categoryId) ?? .null
        AppList {
            if !planner.pocket {
                Section {
                    HStack(spacing: 8) { PeriodChip(planner: planner); Spacer(minLength: 0) }
                        .listRowInsets(EdgeInsets())
                        .listRowBackground(Color.clear)
                }
            }
            if let plan = planner.plan, category.isObject {
                if planner.pocket {
                    year(category, plan)
                    notice(category, plan)
                    ways(category, plan)
                } else {
                    figures(category, plan)
                    notice(category, plan)
                    chart(plan)
                    if TargetChanges.ordinary(category) { tools(plan) }
                    months(category, plan)
                }
                changes(plan)
                recent(category, plan)
                expected(category, plan)
            } else if let problem = planner.problem {
                PlannerFailure(problem: problem) { planner.attempts += 1 }.listRowBackground(Color.clear)
            }
        }
        .groupedList()
        .environment(\.defaultMinListRowHeight, 40)
        .readableWidth(WideLayout.readable + 80)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
        .overlay(alignment: .top) { PlannerProgress(planner: planner) }
        .animation(planner.pocket ? .snappy(duration: 0.35) : nil, value: planner.plan?.stamp)
        .loadPage("planner.treatment", scope: categoryId, version: DayVersion(store.version), into: $treatment) {
            try await store.query("forecastTreatment", ["categoryId": .string(categoryId), "today": .string(Dates.today)])
        }
    }

    // MARK: A phone's

    /// Its year as bars: where Available ends each month for one that keeps money, else what its
    /// target asks for.
    @ViewBuilder private func year(_ category: JSON, _ plan: Plan) -> some View {
        let shown = plan.months.filter { $0.planned && $0.rows[categoryId] != nil }
        let rows = shown.compactMap { $0.rows[categoryId] }
        if !rows.isEmpty {
            let keeps = Set(rows.map(\.available)).count > 1 || !TargetChanges.ordinary(category)
            let currency = store.currency
            let bars = zip(shown, rows).map { month, row -> PlanBar in
                let value = keeps ? row.available : row.target
                return PlanBar(id: month.month, value: value, color: value < 0 ? .urNegative : keeps ? .urPositive : .urAccent, label: PlanBar.label(value, currency),
                               warns: plan.shortfalls[categoryId]?.month == month.month, asleep: row.snoozedUntil != nil,
                               words: AmountPrivacy.spoken("\(row.state.words(planned: true)), \(money(value, currency))"))
            }
            Section {
                VStack(alignment: .leading, spacing: 8) {
                    Text(keeps ? "Available at the end of each month" : "Target each month").font(.footnote.weight(.semibold))
                    PlanBars(bars: bars, lit: marking ?? editing(shown.map(\.month)), height: 150) { from, to, done in
                        let range = min(from, to)...max(from, to)
                        guard done else { return marking = range }
                        marking = nil
                        planner.open(category, from: shown[range.lowerBound].month, through: shown[range.upperBound].month)
                    }
                }
                .padding(.vertical, 6)
            } footer: {
                if TargetChanges.ordinary(category) { Text("Tap a month to change it, or slide across a few.") }
            }
        }
    }

    /// The months being changed, among the bars.
    private func editing(_ months: [String]) -> ClosedRange<Int>? {
        guard case .month(let edit) = planner.panel, edit.category == categoryId, let from = months.firstIndex(of: edit.span.from) else { return nil }
        return from...(months.firstIndex(of: edit.span.through) ?? from)
    }

    @ViewBuilder private func ways(_ category: JSON, _ plan: Plan) -> some View {
        if TargetChanges.ordinary(category) {
            Section {
                if plan.target(categoryId, Dates.addMonths(plan.current, 1))?.addsUp == true {
                    Button { planner.open(.save, category: categoryId) } label: { Label(PlanToolEdit.Kind.save.title, systemImage: PlanToolEdit.Kind.save.symbol) }
                }
                Button { editTarget(categoryId) } label: { Label("Edit target", systemImage: "target") }
            }
        }
    }

    // MARK: Figures

    @ViewBuilder private func figures(_ category: JSON, _ plan: Plan) -> some View {
        let currency = store.currency
        let now = Figures(plan, categoryId), before = planner.original.map { Figures($0, categoryId) }
        let card = !category.text("paymentAccountId").isEmpty
        let target = plan.target(categoryId, plan.current)
        let words = plan.change(categoryId, startingIn: plan.current)?.words
        let tiles: [PlanFigure] = [
            TargetChanges.ordinary(category)
                ? PlanFigure(label: String(localized: "Target now"), value: money(target?.amount ?? 0, currency),
                             note: words.map { TargetFields.say($0, currency: currency) } ?? (target?.addsUp == true ? String(localized: "Each month") : nil))
                : PlanFigure(label: String(localized: "Target now"), value: card ? String(localized: "Follows the card") : String(localized: "No target")),
            PlanFigure(label: String(localized: "Assigned in later months"), value: money(now.assigned, currency), delta: before.map { now.assigned - $0.assigned }),
            card ? PlanFigure(label: String(localized: "Activity in later months"), value: money(now.activity, currency), delta: before.map { now.activity - $0.activity })
                : PlanFigure(label: String(localized: "Spending in later months"), value: money(now.spending, currency), delta: before.map { now.spending - $0.spending }, lessIsBetter: true),
            PlanFigure(label: now.lowest.map { String(localized: "Lowest Available: \(Dates.shortMonthLabel($0.month))") } ?? String(localized: "Lowest Available"),
                       value: money(now.lowest?.available ?? 0, currency), delta: before.map { (now.lowest?.available ?? 0) - ($0.lowest?.available ?? 0) },
                       negative: (now.lowest?.available ?? 0) < 0),
            PlanFigure(label: String(localized: "Available at the end"), value: money(now.end, currency), delta: before.map { now.end - $0.end }, negative: now.end < 0),
        ]
        Section {
            PlanFiguresView(figures: tiles, columns: width >= 620 ? 3 : 2)
                .listRowInsets(EdgeInsets())
                .listRowBackground(Color.clear)
        }
    }

    // MARK: Shortfall

    @ViewBuilder private func notice(_ category: JSON, _ plan: Plan) -> some View {
        let currency = store.currency
        if let refusal = Plan.refusal(category) {
            Section {
                // A category with no target gets one from the target form, from this month.
                let own = category.text("paymentAccountId").isEmpty && category["goal"].text("goal_type") != "LOAN"
                Notice(text: refusal, tone: "info", action: own ? String(localized: "Create target") : nil, onAction: own ? { editTarget(categoryId) } : nil)
                    .plainRow()
            }
        } else if let short = plan.shortfalls[categoryId] {
            let covers = short.perMonth > 0
            let words = String(localized: "In \(Dates.monthLabel(short.month)), Available would be \(money(short.amount, currency)) short.") + " "
                + (covers ? String(localized: "\(money(short.perMonth, currency)) more a month from \(Dates.monthLabel(short.from)) covers it.")
                    : String(localized: "Raise its target before then to cover it."))
            Section {
                VStack(alignment: .leading, spacing: 12) {
                    Label { Text(amounts: words).fixedSize(horizontal: false, vertical: true) } icon: {
                        Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(Color.urWarning)
                    }
                    .font(.subheadline)
                    if covers {
                        ReportFlowLayout(spacing: 8, lineSpacing: 8) {
                            Button("Cover it, \(Dates.shortMonthLabel(short.from)) to \(Dates.shortMonthLabel(short.month))") {
                                planner.add([.raise(category: categoryId, from: short.from, through: short.month, extra: short.perMonth)])
                            }
                            .buttonStyle(.borderedProminent)
                            Button("Raise it from \(Dates.shortMonthLabel(short.from)) on") {
                                planner.add([.raise(category: categoryId, from: short.from, through: nil, extra: short.perMonth)])
                            }
                            .buttonStyle(.bordered)
                        }
                        .font(.subheadline.weight(.semibold))
                        .buttonBorderShape(.capsule)
                    }
                }
                .padding(.vertical, 4)
                .listRowBackground(Color.urWarning.opacity(0.12))
            }
        } else if let last = plan.months.last, last.planned {
            Section {
                Label { Text("Its target covers everything expected through \(Dates.monthLabel(last.month)).") } icon: {
                    Image(systemName: "checkmark.circle.fill").foregroundStyle(Color.urPositive)
                }
                .font(.subheadline)
            }
        }
    }

    // MARK: Chart

    @ViewBuilder private func chart(_ plan: Plan) -> some View {
        let shown = plan.months.filter { $0.rows[categoryId] != nil }
        if !shown.isEmpty {
            Section {
                PlanChart(months: shown, category: categoryId, currency: store.currency, pin: $planner.picked)
                    .equatable()
                    .padding(.vertical, 6)
            }
        }
    }

    // MARK: Changing it

    @ViewBuilder private func tools(_ plan: Plan) -> some View {
        // A one-off and saving up need a target that adds up month to month, so asking for more
        // puts more aside.
        let adds = plan.target(categoryId, Dates.addMonths(plan.current, 1))?.addsUp == true
        Section {
            ForEach([PlanToolEdit.Kind.change] + (adds ? [.oneOff, .save] : []), id: \.self) { kind in
                let open: Bool = { if case .tool(let edit) = planner.panel { edit.kind == kind } else { false } }()
                Button { planner.open(kind, category: categoryId) } label: {
                    Label(kind.title, systemImage: kind.symbol).frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
                }
                .listRowBackground(open ? Color.urAccent.opacity(0.12) : Color.cardBackground)
                .accessibilityAddTraits(open ? .isSelected : [])
            }
        }
    }

    // MARK: Months

    @ViewBuilder private func months(_ category: JSON, _ plan: Plan) -> some View {
        let card = !category.text("paymentAccountId").isEmpty
        let began = plan.months.firstIndex { !$0.rows.isEmpty }.flatMap { $0 > 0 ? plan.months[$0].month : nil }
        let editing: PlanSpan? = { if case .month(let edit) = planner.panel { edit.span } else { nil } }()
        Section {
            PlanMonthsHead(card: card).listRowInsets(PlanMonthRow.insets).alignmentGuide(.listRowSeparatorTrailing) { $0[.trailing] }
            ForEach(plan.months, id: \.month) { month in
                if let row = month.rows[categoryId] {
                    PlanMonthRow(month: month.month, row: row, was: planner.original?.month(month.month)?.rows[categoryId], card: card, planned: month.planned,
                                 now: month.month == plan.current, changes: plan.change(categoryId, startingIn: month.month) != nil,
                                 open: { planner.open(category, from: month.month, through: month.month) })
                        .listRowInsets(PlanMonthRow.insets)
                        .alignmentGuide(.listRowSeparatorTrailing) { $0[.trailing] }
                        .listRowBackground(editing?.contains(categoryId, month.month) == true || planner.picked == month.month ? Color.urAccent.opacity(0.14)
                            : month.month == plan.current ? Color.urAccent.opacity(0.06) : Color.cardBackground)
                }
            }
        } header: {
            Text("By Month")
        } footer: {
            VStack(alignment: .leading, spacing: 6) {
                if TargetChanges.ordinary(category) { Text("Tap a later month to change its target or snooze it. You can snooze this month too.") }
                Text("Later months, in italics, are planned: each target funded, with what's scheduled, bills from targets and everyday spending as the Forecast expects them.")
                if let began { Text("Your budget starts in \(Dates.monthLabel(began)), so the months before it are empty.") }
            }
        }
    }

    // MARK: Changes ahead

    @ViewBuilder private func changes(_ plan: Plan) -> some View {
        let currency = store.currency
        let changes = plan.changes[categoryId] ?? [], snoozes = plan.snoozes[categoryId] ?? []
        if !changes.isEmpty || !snoozes.isEmpty {
            Section("Changes ahead") {
                ForEach(Array(snoozes.enumerated()), id: \.offset) { _, snooze in
                    HStack {
                        VStack(alignment: .leading, spacing: 3) {
                            HStack(spacing: 6) {
                                Text(snooze.when)
                                if snooze.pending { ChangedKey().frame(width: 14, height: 12).accessibilityLabel(Text("Not applied")) }
                            }
                            HStack(spacing: 5) { Image(systemName: "moon.zzz.fill").accessibilityHidden(true); Text("Snoozed") }.font(.footnote)
                                .foregroundStyle(snooze.removed ? Color.secondary : .urSnooze)
                        }
                        .strikethrough(snooze.removed, color: .secondary)
                        Spacer(minLength: 8)
                        if !snooze.removed {
                            Button("End snooze") { planner.snooze(categoryId, from: snooze.from, through: snooze.through, on: false) }
                                .buttonStyle(.borderless).foregroundStyle(Color.urAccent)
                        }
                    }
                }
                ForEach(Array(changes.enumerated()), id: \.offset) { _, change in
                    HStack(spacing: 10) {
                        VStack(alignment: .leading, spacing: 2) {
                            HStack(spacing: 6) {
                                Text(change.when)
                                if change.pending { ChangedKey().frame(width: 14, height: 12).accessibilityLabel(Text("Not applied")) }
                            }
                            Text(amounts: change.removed ? String(localized: "Removed") : what(change, plan, currency)).font(.footnote).foregroundStyle(Color.secondary)
                        }
                        .strikethrough(change.removed, color: .secondary)
                        Spacer(minLength: 8)
                        if !change.removed {
                            Button("Remove") { planner.remove(change, category: categoryId) }.buttonStyle(.borderless).foregroundStyle(Color.urAccent)
                        }
                    }
                }
            }
        }
    }

    /// A month or a few: what each asks for, without "each month" under "Only March". One from a
    /// month on, in the target's own words.
    private func what(_ change: PlanChange, _ plan: Plan, _ currency: String) -> String {
        let amount = money(change.amount, currency)
        guard change.through == nil || plan.target(categoryId, change.from)?.addsUp != true, let words = change.words else { return amount }
        return "\(amount) · \(TargetFields.say(words, currency: currency))"
    }

    // MARK: Recent months

    @ViewBuilder private func recent(_ category: JSON, _ plan: Plan) -> some View {
        let currency = store.currency
        if let usual = (planner.saved ?? plan).usual[categoryId] {
            let next = Dates.addMonths(plan.current, 1)
            let target = (planner.steady ?? plan).target(categoryId, next)
            Section("Recent months") {
                ValueRow(title: String(localized: "Usually spends"), value: money(usual.amount, currency),
                         subtitle: usual.overRunning == 1
                             ? String(localized: "Over its target last month")
                             : usual.overRunning > 1 ? String(localized: "Over its target \(usual.overRunning) months running", locale: .app) : nil)
                PlanRecentBars(usual: usual, currency: currency)
                if TargetChanges.ordinary(category), let target, target.addsUp, usual.raise > target.amount {
                    Button { planner.add([.target(category: categoryId, from: next, through: nil, amount: usual.raise)]) } label: {
                        Label { Text(amounts: String(localized: "Raise the target to \(money(usual.raise, currency))")) } icon: { Image(systemName: "chart.line.uptrend.xyaxis") }
                    }
                }
                VStack(alignment: .leading, spacing: 8) {
                    Text("Plan everyday spending").font(.subheadline)
                    HStack { SpendingChip(planner: planner); Spacer(minLength: 0) }
                }
            }
        }
    }

    // MARK: Expected

    @ViewBuilder private func expected(_ category: JSON, _ plan: Plan) -> some View {
        let currency = store.currency
        let mine = plan.months.flatMap { $0.expected.filter { $0.category == categoryId } }
        // The choice, or a dormant one to reset; not a stale one, which only saving the target itself removes.
        let read = treatment.value.flatMap { !$0.flag("stale") && ($0.flag("offer") || (!$0.text("saved").isEmpty && !$0.text("suppressed").isEmpty)) ? $0 : nil }
        if !mine.isEmpty || read != nil {
            let this = mine.filter { $0.kind == "everyday" && $0.date.hasPrefix(plan.current) }
            let later = mine.filter { $0.kind == "everyday" && !$0.date.hasPrefix(plan.current) }
            let steady = Set(later.map(\.amount)).count == 1
            let everyday = this.map { (String(localized: "Rest of \(Dates.monthLabel(plan.current))"), $0) }
                + (steady ? Array(later.prefix(1)) : later).map { (steady ? String(localized: "Each month") : Dates.monthLabel(String($0.date.prefix(7))), $0) }
            let rows = everyday + mine.filter { $0.kind != "everyday" }.map { (Money.date($0.date), $0) }
            Section("Expected from today") {
                if let read { TreatmentRow(planner: planner, category: categoryId, read: read) }
                ForEach(Array(rows.enumerated()), id: \.offset) { _, row in
                    ValueRow(title: row.0, value: money(row.1.amount, currency), subtitle: row.1.words)
                }
            }
        }
    }
}

private extension View {
    /// A row that's a card of its own on the page.
    func plainRow() -> some View { listRowInsets(EdgeInsets()).listRowBackground(Color.clear) }
}

/// How the Forecast counts the category's target, chosen as the target form chooses it: a change
/// not applied yet, as any other here.
private struct TreatmentRow: View {
    @Environment(BudgetStore.self) private var store
    var planner: Planner
    var category: String
    var read: JSON

    var body: some View {
        let saved = read.text("saved").isEmpty ? "automatic" : read.text("saved")
        let choice = planner.draft.treatment(category) ?? saved
        let choose = Binding(get: { choice }, set: { planner.choose($0, category: category, saved: saved) })
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 6) {
                Text("Forecast treatment")
                if choice != saved { ChangedKey().frame(width: 14, height: 12).accessibilityLabel(Text("Not applied")) }
            }
            if read.flag("offer") {
                Picker("Forecast treatment", selection: choose) {
                    Text("Automatic: \(forecastTreatmentName(read.text("automatic")))").tag("automatic")
                    Text("Everyday spending").tag("everyday")
                    Text("Money set aside").tag("setAside")
                }
                .labelsHidden()
                .pickerStyle(.menu)
                .padding(.leading, -12)
            } else if choice != "automatic" {
                Button("Reset to Automatic") { choose.wrappedValue = "automatic" }.buttonStyle(.borderless)
            } else {
                Text("Automatic").foregroundStyle(Color.secondary)
            }
            Text(amounts: forecastTreatmentHelp(read, choice: choice, currency: store.currency)).font(.footnote).foregroundStyle(Color.secondary)
        }
    }
}

// MARK: - Parts

/// A figure over the plan, and how the changes not applied yet move it.
struct PlanFigure: Hashable {
    var label: String
    var value: String
    var note: String?
    /// What the changes add to it; nil or 0 with none.
    var delta: Int64?
    var negative = false
    var lessIsBetter = false
}

private struct PlanFiguresView: View {
    @Environment(BudgetStore.self) private var store
    var figures: [PlanFigure]
    var columns: Int
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let rows = ReportTilesView.rows(figures, columns: typeSize.isAccessibilitySize ? 1 : columns, lead: columns == 2)
        VStack(spacing: 10) {
            ForEach(rows.indices, id: \.self) { index in
                HStack(alignment: .top, spacing: 10) { ForEach(rows[index], id: \.label) { card($0) } }.fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private func card(_ figure: PlanFigure) -> some View {
        let hidden = AmountPrivacy.shared.hidden
        return VStack(alignment: .leading, spacing: 3) {
            Text(figure.label).font(.caption).foregroundStyle(Color.secondary).lineLimit(2)
            Text(amounts: figure.value).font(.title3.weight(.semibold)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.6)
                .foregroundStyle(figure.negative ? Color.urNegative : Color.primary)
                .contentTransition(.numericText())
                .animation(.smooth(duration: 0.35), value: figure.value)
            if let note = figure.note { Text(amounts: note).font(.caption).foregroundStyle(Color.secondary).lineLimit(3) }
            if let delta = figure.delta, delta != 0 {
                // While amounts are hidden neither the sign nor the colour says which way it moves.
                Text(amounts: String(localized: "\(Money.plus(delta, currency: store.currency)) with the changes")).font(.caption.weight(.medium)).lineLimit(2)
                    .foregroundStyle(hidden ? Color.secondary : (delta < 0) != figure.lessIsBetter ? Color.urNegative : Color.urPositive)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .padding(12)
        .background(Color.cardBackground, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
        .overlay(alignment: .topTrailing) { if figure.delta ?? 0 != 0 { ChangedMark(size: 12) } }
        .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
        .accessibilityElement(children: .combine)
    }
}

/// Available each month, later ones paler, with the month's target as a dashed line.
private struct PlanChart: View, Equatable {
    var months: [PlanMonth]
    var category: String
    var currency: String
    @Binding var pin: String?
    var hidden = AmountPrivacy.shared.hidden

    nonisolated static func == (a: PlanChart, b: PlanChart) -> Bool {
        a.category == b.category && a.currency == b.currency && a.hidden == b.hidden && a.pinned == b.pinned && a.months.count == b.months.count
            && zip(a.months, b.months).allSatisfy { $0.month == $1.month && $0.rows[a.category] == $1.rows[a.category] }
    }

    private let pinned: String?

    init(months: [PlanMonth], category: String, currency: String, pin: Binding<String?>) {
        self.months = months
        self.category = category
        self.currency = currency
        _pin = pin
        pinned = pin.wrappedValue
    }

    var body: some View { chart }

    private var chart: some View {
        func values(_ take: (PlanMonth, Int64) -> Bool) -> [Double] {
            months.map { month in month.rows[category].map { take(month, $0.available) ? Double($0.available) : 0 } ?? 0 }
        }
        let available = String(localized: "Available"), overspent = String(localized: "Overspent"), short = String(localized: "Runs short")
        let series = [
            ReportColumnSeries(key: "available", label: available, color: ReportColors.positive, values: values { !$0.planned && $1 > 0 }),
            ReportColumnSeries(key: "planned", label: available, color: ReportColors.positiveAhead, values: values { $0.planned && $1 > 0 }),
            ReportColumnSeries(key: "overspent", label: overspent, color: ReportColors.negative, values: values { !$0.planned && $1 < 0 }),
            ReportColumnSeries(key: "short", label: short, color: ReportColors.negativeAhead, values: values { $0.planned && $1 < 0 }),
        ]
        func any(_ key: String) -> Bool { series.first { $0.key == key }!.values.contains { $0 != 0 } }
        let target = String(localized: "Target")
        let model = ReportMath.columnModel(
            label: String(localized: "Available at the end of each month, with the month's target as a line"), keys: months.map(\.month),
            series: series.filter { any($0.key) }, format: { money(Int64($0), currency) }, axis: { ReportMath.compactMoney($0) }, unit: nil,
            grouped: true, line: ReportLineOverlay(label: target, color: ReportColors.ink, values: months.map { $0.rows[category].map { Double($0.target) } }, dashed: true), current: nil)
        let legend = [ReportLegendItem(label: available, color: ReportColors.positive)]
            + (any("planned") ? [ReportLegendItem(label: String(localized: "Later months: planned from the targets"), color: ReportColors.positiveAhead)] : [])
            + (any("overspent") ? [ReportLegendItem(label: overspent, color: ReportColors.negative)] : [])
            + (any("short") ? [ReportLegendItem(label: short, color: ReportColors.negativeAhead)] : [])
            + [ReportLegendItem(label: target, color: ReportColors.ink, line: true, dashed: true)]
        return VStack(alignment: .leading, spacing: 10) {
            ReportColumnChart(model: model, height: 190, pin: $pin)
            ReportLegendView(items: legend)
        }
    }
}

/// The heads of the months' columns.
private struct PlanMonthsHead: View {
    var card: Bool
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        if !typeSize.isAccessibilitySize {
            HStack(spacing: 6) {
                Text("Month").frame(maxWidth: .infinity, alignment: .leading)
                ForEach([String(localized: "Target"), String(localized: "Assigned"), card ? String(localized: "Activity") : String(localized: "Spending"), String(localized: "Available")], id: \.self) {
                    Text($0).frame(maxWidth: .infinity, alignment: .trailing)
                }
            }
            .font(.caption2).foregroundStyle(Color.secondary).lineLimit(1).minimumScaleFactor(0.6)
            .accessibilityHidden(true)
        }
    }
}

/// A month of the category: its figures, a planned one's in italics, and what the changes not
/// applied yet did to each. A tap opens it for changing.
private struct PlanMonthRow: View {
    static let insets = EdgeInsets(top: 11, leading: 14, bottom: 11, trailing: 14)

    @Environment(BudgetStore.self) private var store
    @Environment(\.dynamicTypeSize) private var typeSize
    var month: String
    var row: PlanRow
    var was: PlanRow?
    var card: Bool
    var planned: Bool
    var now: Bool
    /// A change of its target starts here.
    var changes: Bool
    var open: () -> Void

    private var columns: [(label: String, value: Int64, was: Int64?, negative: Bool)] {
        let spending: (PlanRow) -> Int64 = { card ? $0.activity : -$0.activity }
        return [(String(localized: "Target"), row.target, was?.target, false), (String(localized: "Assigned"), row.assigned, was?.assigned, false),
                (card ? String(localized: "Activity") : String(localized: "Spending"), spending(row), was.map(spending), false),
                (String(localized: "Available"), row.available, was?.available, row.available < 0)]
    }

    var body: some View {
        let currency = store.currency
        Button(action: open) {
            if typeSize.isAccessibilitySize {
                VStack(alignment: .leading, spacing: 6) {
                    title.font(.headline)
                    ForEach(columns, id: \.label) { ValueRow(title: $0.label, value: money($0.value, currency), color: $0.negative ? .urNegative : .primary) }
                }
            } else {
                HStack(spacing: 6) {
                    title.frame(maxWidth: .infinity, alignment: .leading)
                    ForEach(columns, id: \.label) { column in
                        // The moon for a snoozed month's target, which asks for nothing.
                        let asleep = column.label == columns.first?.label && row.snoozedUntil != nil && row.target == 0
                        let changed = column.was.map { $0 != column.value } ?? false || asleep && was != nil && was?.snoozedUntil == nil
                        HStack(spacing: 3) {
                            if changed { Circle().fill(Color.urAccent).frame(width: 5, height: 5) }
                            if asleep { Image(systemName: "moon.zzz.fill").foregroundStyle(Color.urSnooze) } else { Text(amounts: AppLanguage.leftToRight(Money.bare(column.value, currency: currency))).monospacedDigit()
                                .fontWeight(column.label == columns.last?.label ? .semibold : .regular)
                                .foregroundStyle(column.negative ? Color.urNegative : planned ? Color.primary.opacity(0.75) : Color.primary)
                                .contentTransition(.numericText())
                                .animation(.smooth(duration: 0.3), value: column.value)
                            }
                        }
                        .lineLimit(1).minimumScaleFactor(0.6)
                        .frame(maxWidth: .infinity, alignment: .trailing)
                    }
                }
                .font(.footnote)
                .italic(planned)
            }
        }
        .buttonStyle(.plain)
        .contentShape(Rectangle())
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(words(currency))
        .accessibilityAddTraits(.isButton)
        .accessibilityAction(.default, open)
    }

    private var title: some View {
        HStack(spacing: 3) {
            Text(Dates.shortMonthLabel(month)).fontWeight(now ? .bold : .medium).foregroundStyle(now ? Color.urAccent : Color.primary).lineLimit(1).minimumScaleFactor(0.7)
            if changes { Image(systemName: "arrow.triangle.2.circlepath").font(.system(size: 8, weight: .bold)).foregroundStyle(Color.urAccent) }
        }
    }

    private func words(_ currency: String) -> String {
        let figures = columns.map { column -> String in
            let value = AmountPrivacy.spoken(money(column.value, currency))
            guard let was = column.was, was != column.value else { return "\(column.label) \(value)" }
            return "\(column.label) \(String(localized: "\(value), was \(AmountPrivacy.spoken(money(was, currency)))"))"
        }
        return ([Dates.monthLabel(month), row.state.words(planned: planned)] + figures).joined(separator: ", ")
    }
}

/// The last full months' spending against the target: a bar each, past its target in the
/// warning's colour. Left out while amounts are hidden, as any chart of them is.
private struct PlanRecentBars: View {
    var usual: PlanUsual
    var currency: String

    var body: some View {
        let scale = Double(max(1, usual.months.map { max($0.spent, $0.target) }.max() ?? 1))
        let hidden = AmountPrivacy.shared.hidden
        VStack(spacing: 10) {
            ForEach(usual.months, id: \.month) { month in
                let over = month.target > 0 && month.spent > month.target
                VStack(alignment: .leading, spacing: 4) {
                    HStack(alignment: .firstTextBaseline) {
                        Text(Dates.shortMonthLabel(month.month))
                        Spacer(minLength: 8)
                        Text(amounts: money(month.spent, currency)).monospacedDigit().fontWeight(.semibold).foregroundStyle(over ? Color.urWarning : Color.primary)
                        Text(amounts: month.target > 0 ? "/ \(Money.plain(month.target, currency: currency))" : "").monospacedDigit().foregroundStyle(Color.secondary)
                    }
                    .font(.subheadline)
                    if !hidden {
                        GeometryReader { box in
                            ZStack(alignment: .leading) {
                                Capsule().fill(Color.urZero)
                                Capsule().fill(over ? Color.urWarning : Color.urAccent).frame(width: box.size.width * max(0, Double(month.spent)) / scale)
                                if month.target > 0 {
                                    Rectangle().fill(Color.primary).frame(width: 2, height: 12).offset(x: max(0, box.size.width * Double(month.target) / scale - 2))
                                }
                            }
                        }
                        .frame(height: 8)
                    }
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(Dates.monthLabel(month.month))
                .accessibilityValue("\(String(localized: "Spent")) \(AmountPrivacy.spoken(money(month.spent, currency))), "
                    + (month.target > 0 ? "\(String(localized: "Target")) \(AmountPrivacy.spoken(money(month.target, currency)))" : String(localized: "No target")))
            }
        }
        .padding(.vertical, 2)
    }
}
