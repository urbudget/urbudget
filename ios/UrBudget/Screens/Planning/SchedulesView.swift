import SwiftUI

/// A schedule as its row shows it.
private struct ScheduleItem: Identifiable {
    var id: String
    var schedule: JSON
    var title: String
    var subtitle: String
    var amount: Int64
    var due: Bool
    var paused: Bool
    var once: Bool
    var next: String
}

/// The Scheduled page's rows and figures.
private struct ScheduleListModel {
    var due: [ScheduleItem]
    var coming: [ScheduleItem]
    var paused: [ScheduleItem]
    var finished: [ScheduleItem]

    var isEmpty: Bool { due.isEmpty && coming.isEmpty && paused.isEmpty && finished.isEmpty }

    init(budget: JSON, today: String) {
        var accounts: [String: String] = [:]
        for a in budget.rows("accounts") { accounts[a.text("id")] = a.text("name") }
        var categories: [String: String] = [:]
        for c in budget.rows("categories") { categories[c.text("id")] = c.text("name") }
        let uncategorized = Uncategorized(budget: budget)
        func item(_ schedule: JSON) -> ScheduleItem {
            let t = schedule["transaction"]
            let next = schedule.text("nextDate")
            let paused = schedule.flag("paused")
            let due = !paused && !next.isEmpty && next <= today
            let splits = t.rows("splits")
            let category: String?
            if !t.text("transferAccountId").isEmpty && splits.allSatisfy({ $0.text("categoryId").isEmpty && !$0.flag("unassigned") }) {
                category = nil
            } else if splits.count > 1 {
                category = String(localized: "category.split", defaultValue: "Split", comment: "In place of a category: the transaction is split.")
            } else if let first = splits.first, uncategorized.unassigned(t, first) {
                category = String(localized: "Unassigned")
            } else {
                category = splits.first.flatMap { categories[$0.text("categoryId")] }
            }
            let frequency = schedule.text("frequency")
            let date = Money.date(next)
            let when = next.isEmpty ? String(localized: "Finished") : due ? String(localized: "Due \(date)") : date
            let title = t.text("payee").isEmpty
                ? accounts[t.text("transferAccountId")].map { String(localized: "Transfer: \($0)") } ?? String(localized: "Scheduled transaction")
                : t.text("payee")
            return ScheduleItem(id: schedule.text("id"), schedule: schedule, title: title,
                                subtitle: planningJoined([when, ScheduleFrequency.label(frequency), accounts[t.text("accountId")], category].compactMap { $0 }, separator: " · "),
                                amount: t.long("amount"), due: due, paused: paused, once: !ScheduleFrequency.repeats(frequency), next: next)
        }
        let all = budget.rows("schedules")
        let upcoming = ScheduleMath.upcoming(all)
        let items = upcoming.map(item)
        due = items.filter(\.due)
        coming = items.filter { !$0.due && !$0.paused }
        paused = items.filter(\.paused)
        finished = all.filter { $0.text("nextDate").isEmpty }.map(item)
    }
}

/// What the schedule editor opens with: a schedule to edit, a repeating payment to put on one, or
/// neither for a new one.
private struct ScheduleEditorRequest: Identifiable {
    let id = UUID()
    var schedule: JSON?
    var found: RepeatingPayment?
}

/// Scheduled: what's due in the next 30 days, then every schedule soonest first with paused ones
/// after (SchedulesModal.tsx). Each opens in the editor; swipes and its menu enter, skip, pause or
/// delete it.
struct SchedulesView: View {
    @Environment(BudgetStore.self) private var store
    @State private var editing: ScheduleEditorRequest?
    @State private var deleting: ScheduleItem?
    /// The engine's figures for the next 30 days (`schedulesSummary`).
    @State private var figures = Loaded<JSON>()
    /// The payments the register repeats with no schedule yet (`repeatingPayments`).
    @State private var repeating = Loaded<JSON>()
    /// The schedule search opened this page on (Request 57): scrolled to and marked.
    @Environment(\.searchAnchor) private var searchAnchor

    init() {}

    /// The row search opened Scheduled on: a schedule's own (`schedule:<id>`, when it's still
    /// there), the first that's due for missed payments, the first coming up for bills to fund.
    static func searchRow(_ anchor: String, due: [String], coming: [String], all: [String]) -> String? {
        if anchor.hasPrefix("schedule:") { return all.contains(String(anchor.dropFirst("schedule:".count))) ? anchor : nil }
        switch anchor {
        case "missed": return due.first.map { "schedule:\($0)" }
        case "funding": return coming.first.map { "schedule:\($0)" }
        default: return nil
        }
    }

    var body: some View {
        let model = ScheduleListModel(budget: store.budget ?? [:], today: Dates.today)
        let all = (model.due + model.coming + model.paused + model.finished).map(\.id)
        let marked = searchAnchor.flatMap { Self.searchRow($0, due: model.due.map(\.id), coming: model.coming.map(\.id), all: all) }
        ScrollViewReader { proxy in
            list(model, marked: marked)
                .scrollsToSearchAnchor(proxy, ready: store.budget != nil) { _ in marked }
        }
        .loadPage("schedules.summary", version: DayVersion(store.version), into: $figures) {
            try await store.query("schedulesSummary", ["today": .string(Dates.today)])
        }
        .loadPage("schedules.repeating", version: DayVersion(store.version), into: $repeating) {
            try await store.query("repeatingPayments", ["today": .string(Dates.today), "dismissed": JSON(RepeatingDismissals.load(store.budgetKey).sorted())])
        }
    }

    private func list(_ model: ScheduleListModel, marked: String?) -> some View {
        let currency = store.currency
        return AppList {
            if model.isEmpty {
                EmptyState(title: String(localized: "Nothing scheduled"),
                           detail: String(localized: "Add a transaction with a later date, or choose how often it repeats, and it waits here."),
                           symbol: "calendar.badge.clock", action: String(localized: "Add schedule")) { editing = ScheduleEditorRequest() }
                    .listRowBackground(Color.clear)
            } else {
                Section {
                    summary(figures.value, currency)
                    BillRemindersRow()
                } footer: {
                    Text("A transaction dated ahead waits here and is entered on its date, uncleared and waiting for approval; a repeating one carries on from there.")
                }
            }
            if !model.due.isEmpty {
                Section {
                    ForEach(model.due) { row($0, currency, marked: marked) }
                    Button {
                        let due = model.due
                        store.runCommand("applySchedules", ["through": .string(Dates.today)]) {
                            store.showToast(due.count == 1 ? String(localized: "Entered \(due[0].title).")
                                            : String(localized: "Entered the \(due.count) schedules that were due.", locale: .app), undo: true)
                        }
                    } label: {
                        Label(model.due.count == 1 ? "Enter the one that's due" : "Enter all \(model.due.count) due", systemImage: "arrow.down.to.line")
                    }
                    .disabled(store.busy)
                } header: {
                    Text("Due")
                }
            }
            if !model.coming.isEmpty {
                Section("Coming Up") { ForEach(model.coming) { row($0, currency, marked: marked) } }
            }
            RepeatingPaymentsSection(read: repeating.value) { editing = ScheduleEditorRequest(found: $0) }
            // Loan payments have reminders too, and one that's on can always be turned off.
            if model.isEmpty { Section { BillRemindersRow() } }
            if !model.paused.isEmpty {
                Section("Paused") { ForEach(model.paused) { row($0, currency, marked: marked) } }
            }
            if !model.finished.isEmpty {
                Section {
                    ForEach(model.finished) { row($0, currency, marked: marked) }
                } header: {
                    Text("Finished")
                } footer: {
                    Text("These have nothing left to enter. Delete them, or edit one to give it a new date.")
                }
            }
        }
        .groupedList()
        #if DEBUG
        .onAppear {
            // Debug builds can open the first schedule's form (`-open schedules -editSchedule`), for screenshots.
            guard ProcessInfo.processInfo.arguments.contains("-editSchedule"), editing == nil, let first = model.coming.first ?? model.due.first else { return }
            editing = ScheduleEditorRequest(schedule: first.schedule)
        }
        #endif
        .navigationTitle("Scheduled")
        .inlineTitle()
        .toolbar {
            ToolbarItem(placement: .trailingBar) {
                Button { editing = ScheduleEditorRequest() } label: { Image(systemName: "plus") }
                    .accessibilityLabel("Add schedule")
            }
        }
        .sheet(item: $editing) { ScheduleEditor(schedule: $0.schedule, found: $0.found) }
        .confirmationDialog("Delete this schedule?", isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }),
                            titleVisibility: .visible, presenting: deleting) { item in
            Button("Delete", role: .destructive) {
                store.workflow(ScheduleActions.delete(id: item.id)) { store.showToast(String(localized: "Deleted the schedule for \(item.title)."), undo: true) }
            }
        } message: { item in
            Text("\(item.title) won't be entered again. Transactions it already entered stay. You can undo this.")
        }
    }

    /// The engine's figures (`schedulesSummary`): every occurrence due through the next 30 days,
    /// missed ones included, and what of them is still to come out and in. "—" until first read.
    private func summary(_ figures: JSON?, _ currency: String) -> some View {
        let amount = { (key: String) in figures.map { money($0.long(key), currency) } ?? "—" }
        let comingIn = figures?.long("comingIn") ?? 0
        return Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 12) {
            GridRow {
                Figure(label: String(localized: "Scheduled"), value: figures.map(scheduledCount) ?? "—")
                    .frame(maxWidth: .infinity, alignment: .leading)
                Figure(label: String(localized: "Due in 30 days"), value: figures.map { "\($0.long("due"))" } ?? "—").frame(maxWidth: .infinity, alignment: .leading)
            }
            GridRow {
                Figure(label: String(localized: "Going out"), value: amount("goingOut")).frame(maxWidth: .infinity, alignment: .leading)
                Figure(label: String(localized: "Coming in"), value: amount("comingIn"), color: comingIn > 0 ? .urPositive : .primary)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .padding(.vertical, 4)
        // Entering, skipping or pausing one rolls the counts and sums to what's left, as its row moves.
        .contentTransition(.numericText())
        .accessibilityElement(children: .combine)
        .pageProgress(self.figures)
    }

    /// "4", or "4 · 1 paused" with paused ones.
    private func scheduledCount(_ figures: JSON) -> String {
        let active = figures.long("active"), paused = figures.long("paused")
        guard paused > 0 else { return "\(active)" }
        return String(localized: "\(active) · \(paused) paused", locale: .app)
    }

    private func row(_ item: ScheduleItem, _ currency: String, marked: String?) -> some View {
        Button { editing = ScheduleEditorRequest(schedule: item.schedule) } label: {
            HStack(spacing: 12) {
                PlanningRowIcon(symbol: item.paused ? "pause.fill" : item.once ? "calendar" : "repeat",
                                tint: item.due ? .urWarning : item.paused || item.next.isEmpty ? .secondary : .urAccent)
                VStack(alignment: .leading, spacing: 2) {
                    Text(item.title).foregroundStyle(Color.primary).lineLimit(2)
                    Text(item.subtitle).font(.footnote).foregroundStyle(item.due ? Color.urWarning : .secondary).lineLimit(2)
                }
                Spacer(minLength: 8)
                Text(amounts: Money.plus(item.amount, currency: currency)).monospacedDigit().lineLimit(1).layoutPriority(1).fontWeight(.semibold)
                    .foregroundStyle(item.amount > 0 ? Color.urPositive : .primary)
            }
            .opacity(item.paused || item.next.isEmpty ? 0.6 : 1)
        }
        .accessibilityHint("Opens the schedule")
        .id("schedule:\(item.id)")
        // The one search opened the page on stands out until the page is left.
        .listRowBackground(marked == "schedule:\(item.id)" ? Color.urAccent.opacity(0.12) : Color.cardBackground)
        .swipeActions(edge: .leading, allowsFullSwipe: true) {
            if !item.next.isEmpty {
                Button { enter(item) } label: { Label("Enter", systemImage: "arrow.down.to.line") }.tint(.urAccent)
                Button { skip(item) } label: { Label("Skip", systemImage: "forward.end") }.tint(.gray)
            }
        }
        .swipeActions(edge: .trailing) {
            Button { deleting = item } label: { Label("Delete", systemImage: "trash") }.tint(.urNegative)
            if !item.next.isEmpty {
                Button { pause(item) } label: { Label(item.paused ? "Resume" : "Pause", systemImage: item.paused ? "play" : "pause") }
                    .tint(.urWarning)
            }
        }
        .contextMenu {
            if !item.next.isEmpty {
                Button { enter(item) } label: { Label("Enter now", systemImage: "arrow.down.to.line") }
                Button { skip(item) } label: { Label(item.once ? "Skip it" : "Skip \(Money.date(item.next))", systemImage: "forward.end") }
                Button { pause(item) } label: { Label(item.paused ? "Resume" : "Pause", systemImage: item.paused ? "play" : "pause") }
            }
            Button { editing = ScheduleEditorRequest(schedule: item.schedule) } label: { Label("Edit", systemImage: "pencil") }
            Divider()
            Button(role: .destructive) { deleting = item } label: { Label("Delete", systemImage: "trash") }
        }
    }

    private func enter(_ item: ScheduleItem) {
        store.runCommand("applySchedules", ["through": .string(Dates.today), "selected": .string(item.id)]) {
            store.showToast(String(localized: "Entered \(item.title)."), undo: true)
        }
    }

    private func skip(_ item: ScheduleItem) {
        let date = Money.date(item.next)
        store.runCommand("applySchedules", ["through": .string(Dates.today), "selected": .string(item.id), "skip": true]) {
            store.showToast(item.once ? String(localized: "Skipped \(item.title). It won't be entered.")
                            : String(localized: "Skipped \(item.title) on \(date)."), undo: true)
        }
    }

    private func pause(_ item: ScheduleItem) {
        store.workflow(ScheduleActions.paused(id: item.id, !item.paused)) {
            store.showToast(item.paused ? String(localized: "Resumed \(item.title).")
                            : String(localized: "Paused \(item.title). It won't be entered until you resume it."), undo: true)
        }
    }
}
