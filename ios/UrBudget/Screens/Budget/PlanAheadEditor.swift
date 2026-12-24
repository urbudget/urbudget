import SwiftUI

// What's being changed on a phone's planner: a category's month (or several), the income, or
// something to save up for. It comes up over the page's foot with the bars still in view above it,
// which show the plan with what's typed as it's typed; on an open fold it has the far side. Its own
// button saves it, with Undo.

/// The editor as a sheet, as tall as what's in it. It keeps what it showed while it goes away.
struct PlanAheadSheet: View {
    var planner: Planner
    var editTarget: (String) -> Void
    @State private var shown: PlannerPanel?
    @State private var height: CGFloat
    private var keypad: Bool { (planner.panel ?? shown)?.amount.keypad == true }

    /// How tall each editor was last, so it rises to its height rather than settling at it once it's up.
    private static var heights: [String: CGFloat] = ["month": 410, "month typing": 436]

    init(planner: Planner, editTarget: @escaping (String) -> Void) {
        self.planner = planner
        self.editTarget = editTarget
        _height = State(initialValue: Self.heights[Self.kind(planner.panel)] ?? 420)
    }

    private static func kind(_ panel: PlannerPanel?) -> String {
        let name = switch panel { case .month: "month"; case .income: "income"; case .tool: "tool"; case nil: "" }
        return name + (panel?.amount.keypad == true ? " typing" : "")
    }

    var body: some View {
        VStack(spacing: 0) {
            if let panel = planner.panel ?? shown {
                PlanAheadEditor(planner: planner, panel: panel, editTarget: editTarget).id(panel.id).transition(.identity)
                    .fixedSize(horizontal: false, vertical: true)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0; Self.heights[Self.kind(panel)] = $0 }
            }
        }
        .frame(maxHeight: .infinity, alignment: .top)
        .onChange(of: planner.panel?.id, initial: true) { _, _ in if let panel = planner.panel { shown = panel } }
        // Longer than the screen (large text, a phone folded up), it scrolls.
        .modifier(ScrollsPast(height: height))
        // The keypad's colour goes on to the sheet's foot, under it.
        .background(alignment: .bottom) { if keypad { Color.keypadBackground.frame(height: 90).ignoresSafeArea(edges: .bottom) } }
        .sheetDetents([.height(height)])
        .presentationDragIndicator(.visible)
        .presentationCornerRadius(28)
        // The bars above it go on working: another month picked there is the one being changed.
        .presentationBackgroundInteraction(.enabled)
        .presentationContentInteraction(.scrolls)
    }
}

/// Scrolls what's taller than the room it has.
private struct ScrollsPast: ViewModifier {
    var height: CGFloat
    @State private var room: CGFloat = .infinity

    func body(content: Content) -> some View {
        ScrollView { content }
            .scrollBounceBehavior(.basedOnSize)
            .scrollDisabled(height <= room + 1)
            .scrollIndicators(.hidden)
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { room = $0 }
    }
}

struct PlanAheadEditor: View {
    @Environment(BudgetStore.self) private var store
    var planner: Planner
    var panel: PlannerPanel
    var editTarget: (String) -> Void

    var body: some View {
        let amount = panel.amount
        VStack(spacing: 14) {
            Group {
                switch panel {
                case .month(let edit): PlanAheadMonth(planner: planner, edit: edit, editTarget: editTarget, save: save)
                case .income(let edit): PlanAheadIncome(planner: planner, edit: edit)
                case .tool(let edit): PlanAheadSaving(planner: planner, edit: edit, save: save)
                }
            }
            .padding(.horizontal, 18)
            if amount.keypad {
                AmountKeypad(pad: amount.pad) { amount.keypad = false }
                    .frame(maxWidth: .infinity)
                    .background(Color.keypadBackground)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .padding(.top, 20)
        .padding(.bottom, amount.keypad ? 0 : 4)
        .frame(maxWidth: 560)
        .frame(maxWidth: .infinity)
        .background(Color.groupedBackground)
        .animation(.snappy(duration: 0.25), value: amount.keypad)
        .onChange(of: amount.pad.text) { _, _ in amount.problem = nil }
        .accessibilityElement(children: .contain)
        .accessibilityAction(.escape) { planner.cancel() }
    }

    /// Saves what's typed, or says why it can't be yet.
    private func save() {
        let amount = panel.amount
        if amount.value == nil || amount.value == 0 && !isMonth { amount.problem = String(localized: "Enter an amount."); return }
        if case .tool(let edit) = panel {
            if edit.category.isEmpty { amount.problem = String(localized: "Choose a category"); return }
            if let refusal = edit.refusal { amount.problem = refusal; return }
        }
        planner.keep()
    }

    private var isMonth: Bool { if case .month = panel { true } else { false } }
}

/// The editor's main button.
private struct PlanSaveButton: View {
    var ready: Bool
    var action: () -> Void

    var body: some View {
        Button(action: action) { Text("Save").fontWeight(.semibold).frame(maxWidth: .infinity) }
            .buttonStyle(.borderedProminent).buttonBorderShape(.capsule).controlSize(.large)
            .disabled(!ready)
    }
}

/// What a month would leave, as it was and with what's typed.
private struct PlanLeftLine: View {
    var planner: Planner
    var before: Plan
    var month: String

    var body: some View {
        let was = left(before), trying = !planner.trial.isEmpty
        if let now = trying ? left(planner.plan) : was {
            PlanChangeLine(title: String(localized: "\(Dates.monthName(month)) leaves"), from: trying ? was : nil, to: now)
        }
    }

    private func left(_ plan: Plan?) -> Int64? { plan?.outlook.months.first { $0.month == month }?.left }
}

// MARK: - A category's month

private struct PlanAheadMonth: View {
    @Environment(BudgetStore.self) private var store
    var planner: Planner
    @Bindable var edit: PlanMonthEdit
    var editTarget: (String) -> Void
    var save: () -> Void

    var body: some View {
        let category = store.budget?.row("categories", id: edit.category) ?? .null
        let several = edit.reach == .several
        let row = planner.plan?.row(edit.category, edit.from)
        VStack(alignment: .leading, spacing: 14) {
            PlanPanelHead(title: category.text("name"),
                          detail: several ? "\(Plan.span(edit.from, edit.through)) · \(String(localized: "\(Plan.months(edit.from, edit.through)) months", locale: .app))" : Dates.monthLabel(edit.from),
                          close: planner.cancel) {
                if !several, let row, row.state == .overspent || row.state == .snoozed { StatePill(state: row.state, planned: true) }
            }
            if edit.asleep, let until = edit.row?.snoozedUntil {
                SnoozeNote(until: until, loan: edit.row?.loan == true, bills: edit.row?.state == .underfunded) { EmptyView() }
                    .padding(12)
                    .background(Color.urSnooze.opacity(0.12), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                HStack(spacing: 10) {
                    SnoozeButton(label: String(localized: "End snooze"), on: true, wide: true) { snooze(false) }
                    yearButton(category)
                }
            } else if edit.can {
                PlanAmountField(label: several ? String(localized: "Target each month") : String(localized: "Target"), amount: edit, base: edit.base)
                if !edit.keypad, !choices.isEmpty { QuickAmounts(amount: edit, choices: choices) }
                if edit.addsUp, !several, !edit.keypad {
                    Picker("Which months", selection: $edit.reach) {
                        Text(Plan.only(Dates.monthName(edit.from))).tag(PlanMonthEdit.Reach.only)
                        Text("From \(Dates.monthName(edit.from)) on").tag(PlanMonthEdit.Reach.on)
                    }
                    .pickerStyle(.segmented)
                }
                FormErrorView(message: edit.problem)
                PlanOutcome(planner: planner, category: edit.category, before: edit.before, ends: accumulates) {
                    PlanLeftLine(planner: planner, before: edit.before, month: edit.from)
                }
                if !edit.keypad {
                    PlanSaveButton(ready: !edit.edits.isEmpty && planner.problem == nil, action: save)
                    HStack(spacing: 10) {
                        if edit.snoozable {
                            SnoozeButton(label: edit.row?.loan == true ? String(localized: "Snooze extra payment") : String(localized: "Snooze"), on: false, wide: true) { snooze(true) }
                        }
                        yearButton(category)
                    }
                }
            } else {
                Text(Plan.refusal(category) ?? String(localized: "Its target saves up by a date, so it changes from a month on: open one month."))
                    .font(.subheadline).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
                if edit.snoozable || Plan.has(category) {
                    HStack(spacing: 10) {
                        if category.text("paymentAccountId").isEmpty, category["goal"].text("goal_type") != "LOAN", !TargetChanges.ordinary(category) {
                            Button { editTarget(edit.category) } label: { Text("Create target").fontWeight(.semibold).frame(maxWidth: .infinity).padding(.vertical, 2) }
                                .buttonStyle(.borderedProminent).buttonBorderShape(.capsule).font(.subheadline)
                        }
                        if edit.snoozable {
                            SnoozeButton(label: edit.row?.loan == true ? String(localized: "Snooze extra payment") : String(localized: "Snooze"), on: false, wide: true) { snooze(true) }
                        }
                        yearButton(category)
                    }
                }
            }
        }
    }

    /// It keeps money from month to month, so where that ends up matters.
    private var accumulates: Bool {
        guard let end = edit.before.end(edit.category), let first = edit.before.outlook.months.first?.month else { return false }
        return end.available != edit.before.row(edit.category, first)?.available
    }

    /// Amounts a tap away: what it usually spends, and what covers it where it runs short.
    private var choices: [(label: String, value: Int64)] {
        var out: [(String, Int64)] = []
        if let usual = edit.before.usual[edit.category], usual.raise > 0, usual.raise != edit.base, edit.addsUp {
            out.append((String(localized: "Usually spends \(money(usual.raise, store.currency))"), usual.raise))
        }
        return out + edit.choices
    }

    private func snooze(_ on: Bool) { planner.snooze(edit.category, from: edit.from, through: edit.span.through, on: on) }

    @ViewBuilder private func yearButton(_ category: JSON) -> some View {
        if Plan.has(category), planner.page != edit.category {
            Button { planner.open(page: edit.category, month: edit.from) } label: {
                HStack(spacing: 6) { Image(systemName: "chart.bar.fill").accessibilityHidden(true); Text("Its year") }
                    .foregroundStyle(Color.urAccent).lineLimit(1).frame(maxWidth: .infinity).padding(.vertical, 2)
            }
            .buttonStyle(.bordered).buttonBorderShape(.capsule).font(.subheadline.weight(.semibold))
        }
    }
}

// MARK: - Income

private struct PlanAheadIncome: View {
    var planner: Planner
    @Bindable var edit: PlanIncomeEdit

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            PlanPanelHead(title: String(localized: "Expected income"),
                          detail: edit.later ? Dates.monthLabel(edit.month) : String(localized: "The income you expect each month, to compare with what your targets ask for."),
                          close: planner.cancel) { EmptyView() }
            PlanAmountField(label: String(localized: "Expected income"), amount: edit, base: edit.was ?? 0)
            if edit.later, !edit.keypad {
                Picker("Which months", selection: $edit.only) {
                    Text(Plan.only(Dates.monthName(edit.month))).tag(true)
                    Text("From \(Dates.monthName(edit.month)) on").tag(false)
                }
                .pickerStyle(.segmented)
            }
            FormErrorView(message: edit.problem)
            if edit.later, let before = planner.saved { PlanLeftLine(planner: planner, before: before, month: edit.month).font(.footnote) }
            if !edit.keypad { PlanIncomeActions(planner: planner, edit: edit) }
        }
    }
}

// MARK: - Saving up for something

private struct PlanAheadSaving: View {
    @Environment(BudgetStore.self) private var store
    var planner: Planner
    @Bindable var edit: PlanToolEdit
    var save: () -> Void

    var body: some View {
        let currency = store.currency
        // From a category's own page, it's for that one.
        let fixed = planner.page != nil
        VStack(alignment: .leading, spacing: 14) {
            PlanPanelHead(title: edit.kind.title, detail: fixed ? store.budget?.row("categories", id: edit.category)?.text("name") : String(localized: "Split over the months until you need it, then back to normal."),
                          close: planner.cancel) { EmptyView() }
            PlanAmountField(label: String(localized: "What it costs"), amount: edit, base: 0)
            if !edit.keypad {
                VStack(spacing: 0) {
                    if !fixed {
                        HStack {
                            Text("Category")
                            Spacer(minLength: 12)
                            Picker("Category", selection: $edit.category) {
                                if edit.category.isEmpty { Text("Choose a category").tag("") }
                                ForEach(groups, id: \.name) { group in
                                    Section(group.name) { ForEach(group.categories, id: \.planId) { Text($0.text("name")).tag($0.text("id")) } }
                                }
                            }
                            .labelsHidden()
                        }
                        .frame(minHeight: 44)
                        Hairline()
                    }
                    MonthRow(title: String(localized: "Needed by"), month: $edit.month, limits: MonthLimits(earliest: edit.next, latest: Dates.addMonths(edit.before.current, PlanPeriod.longest)))
                        .frame(minHeight: 44)
                }
                .padding(.horizontal, 14).padding(.vertical, 2)
                .background(Color.cardBackground, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            }
            FormErrorView(message: edit.problem ?? (edit.value ?? 0 > 0 ? edit.refusal : nil))
            if let value = edit.value, value > 0, edit.refusal == nil {
                Text(amounts: String(localized: "\(money(edit.perMonth, currency)) more a month from \(Dates.shortMonthLabel(edit.next)) through \(Dates.shortMonthLabel(edit.month)), then back."))
                    .font(.footnote).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true).contentTransition(.numericText())
            }
            if !edit.keypad { PlanSaveButton(ready: !edit.edits.isEmpty && planner.problem == nil, action: save) }
        }
    }

    /// The categories whose target adds up month to month, so asking for more puts more aside.
    private var groups: [(name: String, categories: [JSON])] {
        orderedGroups(store.budget ?? .null) { Plan.has($0) && edit.before.target($0.text("id"), edit.next)?.addsUp == true }
    }
}
