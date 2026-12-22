import SwiftUI

// What's being changed in the planner: a month's target (or several months'), the income expected
// in one, or one of a plan page's tools. On a phone it stands under the page, which keeps the square
// in view and shows the plan with what's typed as it's typed; on a wide window or a fold it has the
// side beside the page.

struct PlannerPanelView: View {
    var planner: Planner
    var panel: PlannerPanel
    /// As tall as it may stand under the page; nil beside it, where it has the whole height.
    var room: CGFloat?
    /// The Budget page's target form for a category, at this month.
    var editTarget: (String) -> Void
    @State private var height: CGFloat = 0
    @State private var chrome: CGFloat = 0

    var body: some View {
        let amount = panel.amount
        VStack(spacing: 0) {
            if room != nil { Hairline() }
            ScrollView {
                Group {
                    switch panel {
                    case .month(let edit): PlanMonthEditor(planner: planner, edit: edit, editTarget: editTarget)
                    case .income(let edit): PlanIncomeEditor(planner: planner, edit: edit)
                    case .tool(let edit): PlanToolEditor(planner: planner, edit: edit)
                    }
                }
                .padding(.horizontal, 16)
                .padding(.top, room == nil ? 20 : 12)
                .padding(.bottom, 8)
                .frame(maxWidth: 560)
                .frame(maxWidth: .infinity)
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
            }
            .scrollIndicators(.hidden)
            .scrollBounceBehavior(.basedOnSize)
            .frame(height: room.map { min(height, max(120, $0 - chrome)) })
            VStack(spacing: 0) {
                if amount.keypad {
                    AmountKeypad(pad: amount.pad) { finish() }
                        .frame(maxWidth: 560)
                        .frame(maxWidth: .infinity)
                        .background(Color(light: 0xD1D3D9, dark: 0x1D2133).ignoresSafeArea())
                        .transition(.move(edge: .bottom).combined(with: .opacity))
                } else {
                    PlanPanelActions(planner: planner, panel: panel, finish: finish)
                        .padding(.horizontal, 16)
                        .padding(.top, 6)
                        .padding(.bottom, room == nil ? 12 : 4)
                        .frame(maxWidth: 560)
                }
            }
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { chrome = $0 }
        }
        .frame(maxHeight: room == nil ? .infinity : nil, alignment: .top)
        .background(Color.groupedBackground.ignoresSafeArea())
        .animation(.snappy(duration: 0.25), value: amount.keypad)
        .onChange(of: amount.pad.text) { _, _ in amount.problem = nil }
        .accessibilityElement(children: .contain)
        .accessibilityAction(.escape) { planner.cancel() }
    }

    /// The keypad's Done and the panel's button: keeps the change, or says why it can't be one yet.
    private func finish() {
        let amount = panel.amount
        switch panel {
        case .month(let edit) where !edit.can || edit.asleep: planner.cancel()
        case .tool(let edit) where edit.value == 0: amount.problem = String(localized: "Enter an amount.")
        case .tool(let edit) where edit.value != nil && edit.refusal != nil: amount.problem = edit.refusal
        case .income: amount.keypad = false
        default:
            if amount.value == nil { amount.problem = String(localized: "Enter an amount.") } else { planner.keep() }
        }
    }
}

/// The panel's one button: Keep this change once there's one, else Done; Save for income, which is
/// saved at once.
private struct PlanPanelActions: View {
    @Environment(BudgetStore.self) private var store
    var planner: Planner
    var panel: PlannerPanel
    var finish: () -> Void
    @State private var saving = false

    var body: some View {
        if case .income(let edit) = panel {
            HStack(spacing: 10) {
                if edit.starts {
                    Button("Remove this month's change") { save(edit, amount: nil) }.buttonStyle(.bordered)
                }
                Button { save(edit, amount: edit.value) } label: { wide(Text("Save")) }
                    .buttonStyle(.borderedProminent)
            }
            .buttonBorderShape(.capsule)
            .controlSize(.large)
            .lockedWhileSaving(saving)
        } else if case .month(let edit) = panel, !edit.can || edit.asleep {
            Button { planner.cancel() } label: { wide(Text("Close")) }
                .buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.large)
        } else {
            Button(action: finish) { wide(planner.wanted.isEmpty ? Text("Done") : Text("Keep this change")) }
                .buttonStyle(.borderedProminent).buttonBorderShape(.capsule).controlSize(.large)
        }
    }

    private func wide(_ text: Text) -> some View { text.fontWeight(.semibold).lineLimit(1).minimumScaleFactor(0.8).frame(maxWidth: .infinity) }

    /// Expected income is the budget's own, not the plan's: saved at once, with Undo. The changes
    /// not applied yet stay as they are.
    private func save(_ edit: PlanIncomeEdit, amount: Int64?) {
        if amount == nil, !edit.starts || edit.value == nil, edit.value == nil || !edit.starts {
            edit.problem = String(localized: "Enter an amount.")
            return
        }
        if let amount, amount == edit.was, edit.starts || !edit.later { return planner.cancel() }
        saving = true
        Task {
            defer { saving = false }
            do {
                let change = try await store.plan(from: planner.period.from, to: planner.period.to,
                                                  edits: [PlanEdit.income(month: edit.month, amount: amount, only: edit.only)])
                try await store.committing(change.steps.map { ($0.text("method"), $0["params"]) })
                store.showToast(String(localized: "Expected income saved"), undo: true)
                planner.cancel()
            } catch {
                edit.problem = error.localizedDescription
            }
        }
    }
}

// MARK: - A month's target

private struct PlanMonthEditor: View {
    @Environment(BudgetStore.self) private var store
    var planner: Planner
    @Bindable var edit: PlanMonthEdit
    var editTarget: (String) -> Void
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let category = store.budget?.row("categories", id: edit.category) ?? .null
        let current = edit.before.current
        let month = planner.plan?.month(edit.from)
        let row = month?.rows[edit.category]
        let several = edit.reach == .several
        VStack(alignment: .leading, spacing: 10) {
            PlanPanelHead(title: category.text("name"), detail: several ? "\(Plan.span(edit.from, edit.through)) · \(monthsCount(Plan.months(edit.from, edit.through)))" : Dates.monthLabel(edit.from),
                          close: planner.cancel) {
                if !several, let row { StatePill(state: row.state, planned: edit.from > current) }
            }
            if edit.asleep, let until = edit.row?.snoozedUntil {
                SnoozeNote(until: until, loan: edit.row?.loan == true, bills: edit.row?.state == .underfunded) {
                    SnoozeButton(label: String(localized: "End snooze"), on: true) { snooze(false) }
                }
                .padding(12)
                .background(Color.urSnooze.opacity(0.12), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            } else if edit.can {
                PlanAmountField(label: several ? String(localized: "Target each month") : String(localized: "Target"), amount: edit, base: edit.base)
                if several, let low = edit.targets.min(), let high = edit.targets.max(), low != high {
                    Text(amounts: String(localized: "Now from \(money(low, store.currency)) to \(money(high, store.currency))"))
                        .font(.footnote).foregroundStyle(Color.secondary)
                }
                FormErrorView(message: edit.problem)
                PlanOutcome(planner: planner, category: edit.category, before: edit.before)
                QuickAmounts(amount: edit, choices: edit.choices)
                // The keypad has the room of what the amount doesn't need while it's typed.
                if edit.addsUp, !edit.keypad {
                    ChoiceChips(label: "Which months", choices: [
                        (.only, Plan.only(Dates.shortMonthLabel(edit.from))), (.on, String(localized: "From \(Dates.shortMonthLabel(edit.from)) on")),
                        (.several, String(localized: "Several months")),
                    ], selection: $edit.reach)
                    if several {
                        MonthRow(title: String(localized: "Through"), month: $edit.through,
                                 limits: MonthLimits(earliest: Dates.addMonths(edit.from, 1), latest: Dates.addMonths(edit.from, PlanPeriod.longest - 1)))
                    }
                }
            } else {
                Text(Plan.refusal(category) ?? (edit.from <= current
                    ? String(localized: "What happened, or is happening now. Targets can change from \(Dates.monthLabel(Dates.addMonths(current, 1))).")
                    : String(localized: "Its target saves up by a date, so it changes from a month on: open one month.")))
                    .font(.footnote).foregroundStyle(Color.secondary)
            }
            if !edit.keypad {
                if edit.snoozable {
                    SnoozeButton(label: edit.row?.loan == true ? String(localized: "Snooze extra payment")
                        : several ? String(localized: "Snooze these months") : String(localized: "Snooze this month"), on: false, wide: true) { snooze(true) }
                }
                if !several, let row { figures(category, row, month: month, current: current) }
                links(category, current: current)
            }
        }
    }

    /// Among the changes not applied yet at once, as the calendar behind then shows.
    private func snooze(_ on: Bool) { planner.snooze(edit.category, from: edit.from, through: edit.span.through, on: on) }

    private func monthsCount(_ count: Int) -> String { String(localized: "\(count) months", locale: .app) }

    /// How the month's Available adds up, as the Budget page's month says it: what the month before
    /// left, what's assigned, less what's spent.
    @ViewBuilder private func figures(_ category: JSON, _ row: PlanRow, month: PlanMonth?, current: String) -> some View {
        let currency = store.currency
        let card = !category.text("paymentAccountId").isEmpty
        let shown: [(String, Int64, Bool)] = (edit.can ? [] : [(String(localized: "Target"), row.target, false)]) + [
            (String(localized: "Carried over"), row.carried, false), (String(localized: "Assigned"), row.assigned, false),
            card ? (String(localized: "Activity"), row.activity, false) : (String(localized: "Spending"), -row.activity, false),
            (String(localized: "Available"), row.available, row.available < 0),
        ]
        let ending = edit.from == current ? month?.ending[edit.category] : nil
        VStack(alignment: .leading, spacing: 8) {
            if typeSize.isAccessibilitySize {
                ForEach(shown, id: \.0) { ValueRow(title: $0.0, value: money($0.1, currency), color: $0.2 ? .urNegative : .primary) }
            } else {
                HStack(alignment: .top, spacing: 8) {
                    ForEach(shown, id: \.0) { figure in
                        VStack(alignment: .leading, spacing: 2) {
                            Text(figure.0).font(.caption2).foregroundStyle(Color.secondary).lineLimit(1).minimumScaleFactor(0.7)
                            Text(amounts: Money.plain(figure.1, currency: currency)).font(.footnote.weight(.semibold)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.6)
                                .foregroundStyle(figure.2 ? Color.urNegative : Color.primary)
                                .contentTransition(.numericText())
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .accessibilityElement(children: .combine)
                    }
                }
                .animation(.smooth(duration: 0.3), value: row)
            }
            if let ending, ending != row.available {
                ValueRow(title: String(localized: "Available at the end of \(Dates.shortMonthLabel(current))"), value: money(ending, currency), color: ending < 0 ? .urNegative : .primary)
                    .font(.footnote)
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .background(Color.cardBackground, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
    }

    @ViewBuilder private func links(_ category: JSON, current: String) -> some View {
        // This month's target, or a first one, is the target form's to change: a card's and a
        // linked loan's come from the card and the loan.
        let own = category.text("paymentAccountId").isEmpty && category["goal"].text("goal_type") != "LOAN"
        let here = own && edit.reach != .several && (edit.from == current || !TargetChanges.ordinary(category))
        let opens = Plan.has(category) && planner.page != edit.category
        if here || edit.starts || opens {
            ReportFlowLayout(spacing: 18, lineSpacing: 8) {
                if here {
                    Button(TargetChanges.ordinary(category) ? "Edit target" : "Create target") { planner.cancel(); editTarget(edit.category) }
                }
                if edit.starts, let change = edit.before.change(edit.category, startingIn: edit.from) {
                    Button("Remove this month's change") { planner.remove(change, category: edit.category) }
                }
                if opens { Button("Open its plan") { planner.open(page: edit.category, month: edit.from) } }
            }
            .font(.subheadline.weight(.semibold))
            .buttonStyle(.borderless)
            .foregroundStyle(Color.urAccent)
        }
    }
}

// MARK: - Expected income

private struct PlanIncomeEditor: View {
    @Environment(BudgetStore.self) private var store
    var planner: Planner
    @Bindable var edit: PlanIncomeEdit

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            PlanPanelHead(title: edit.later ? String(localized: "Income expected in \(Dates.monthLabel(edit.month))") : String(localized: "Expected income"),
                          detail: edit.later ? nil : String(localized: "The income you expect each month, to compare with what your targets ask for."),
                          close: planner.cancel) { EmptyView() }
            PlanAmountField(label: String(localized: "Expected income"), amount: edit, base: edit.was ?? 0)
            if edit.later {
                ChoiceChips(label: "Which months", choices: [
                    (true, Plan.only(Dates.shortMonthLabel(edit.month))), (false, String(localized: "From \(Dates.shortMonthLabel(edit.month)) on")),
                ], selection: $edit.only)
            }
            FormErrorView(message: edit.problem)
        }
        .onAppear { edit.keypad = true }
    }
}

// MARK: - A plan page's tools

extension PlanToolEdit.Kind {
    var title: String {
        switch self {
        case .change: String(localized: "Change the target from a month")
        case .oneOff: String(localized: "Add a one-off")
        case .save: String(localized: "Save up for something")
        }
    }

    var symbol: String {
        switch self {
        case .change: "arrow.triangle.2.circlepath"
        case .oneOff: "sparkles"
        case .save: "banknote"
        }
    }
}

private struct PlanToolEditor: View {
    @Environment(BudgetStore.self) private var store
    var planner: Planner
    @Bindable var edit: PlanToolEdit

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            PlanPanelHead(title: edit.kind.title, detail: what, close: planner.cancel) { EmptyView() }
            PlanAmountField(label: edit.kind == .change ? String(localized: "New target") : edit.kind == .oneOff ? String(localized: "Extra in that month") : String(localized: "What it costs"),
                            amount: edit, base: edit.kind == .change ? edit.target : 0)
            if edit.kind == .change { QuickAmounts(amount: edit, choices: PlanMonthEdit.tenPercent(edit.target)) }
            MonthRow(title: edit.kind == .change ? String(localized: "target.change.fromLabel", defaultValue: "From", comment: "Month a target change starts.") : edit.kind == .oneOff ? String(localized: "Month") : String(localized: "Needed by"),
                     month: $edit.month, limits: MonthLimits(earliest: edit.next))
            FormErrorView(message: edit.problem ?? (edit.value ?? 0 > 0 ? edit.refusal : nil))
            PlanOutcome(planner: planner, category: edit.category, before: edit.before) { lead }
        }
        .onAppear { edit.keypad = true }
    }

    private var what: String {
        switch edit.kind {
        case .change: String(localized: "Its kind of target stays the same; the amount changes from that month on.")
        case .oneOff: String(localized: "That month's target goes up by this much, and back the month after.")
        case .save: String(localized: "Spread over the months until then, and back after.")
        }
    }

    /// What it does to the target, in the words of the month editor's choices.
    @ViewBuilder private var lead: some View {
        let currency = store.currency
        if let value = edit.value, value > 0, edit.refusal == nil {
            switch edit.kind {
            case .change:
                PlanChangeLine(title: String(localized: "From \(Dates.shortMonthLabel(edit.month)) on"), from: edit.target, to: value)
            case .oneOff:
                PlanChangeLine(title: Plan.only(Dates.shortMonthLabel(edit.month)), from: edit.target, to: edit.target + value)
            case .save:
                Text(amounts: String(localized: "\(money(edit.perMonth, currency)) more a month from \(Dates.shortMonthLabel(edit.next)) through \(Dates.shortMonthLabel(edit.month)), then back."))
            }
        }
    }
}

// MARK: - Parts

/// The panel's heading: what's being changed, and the way out that takes it back.
private struct PlanPanelHead<Mark: View>: View {
    var title: String
    var detail: String?
    var close: () -> Void
    @ViewBuilder var mark: Mark

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.headline).lineLimit(2).accessibilityAddTraits(.isHeader)
                if let detail { Text(detail).font(.subheadline).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true) }
            }
            Spacer(minLength: 6)
            mark
            Button(action: close) {
                Image(systemName: "xmark.circle.fill").font(.title2).symbolRenderingMode(.hierarchical).foregroundStyle(Color.secondary)
                    .frame(width: 32, height: 32).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text("Cancel"))
            .keyboardShortcut(.cancelAction)
        }
    }
}

/// How a category stands in a month, in a soft pill of the state's colour.
struct StatePill: View {
    var state: PlanState
    var planned: Bool

    var body: some View {
        HStack(spacing: 4) {
            if state == .snoozed { Image(systemName: "moon.zzz.fill").accessibilityHidden(true) }
            Text(state.words(planned: planned))
        }
            .font(.caption.weight(.semibold))
            .foregroundStyle(state == .none || state == .empty ? Color.secondary : state.color)
            .lineLimit(2).multilineTextAlignment(.trailing)
            .padding(.horizontal, 9).padding(.vertical, 5)
            .background((state == .none || state == .empty ? Color.urZero : state.color.opacity(0.14)), in: Capsule())
    }
}

/// The amount with − and + either side of it; a tap on it brings up the keypad.
struct PlanAmountField: View {
    @Environment(BudgetStore.self) private var store
    var label: String
    var amount: PlanAmount
    /// Where − and + step from while nothing's typed.
    var base: Int64

    var body: some View {
        let currency = store.currency
        VStack(alignment: .leading, spacing: 4) {
            Text(label).font(.footnote).foregroundStyle(Color.secondary).accessibilityHidden(true)
            HStack(spacing: 8) {
                step("minus", String(localized: "Less"), up: false)
                Button { amount.keypad.toggle() } label: {
                    PadAmount(pad: amount.pad, currency: currency, color: amount.keypad ? .urAccent : .primary)
                        .frame(maxWidth: .infinity).frame(height: 48)
                        .padding(.horizontal, 8)
                        .background(Color.cardBackground, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                        .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(amount.keypad ? Color.urAccent : .clear, lineWidth: 1.5))
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(Text(label))
                .accessibilityValue(amount.pad.spoken(currency))
                .accessibilityAdjustableAction { direction in
                    switch direction {
                    case .increment: amount.step(up: true, from: base)
                    case .decrement: amount.step(up: false, from: base)
                    @unknown default: break
                    }
                }
                step("plus", String(localized: "reports.legend.more", defaultValue: "More", comment: "Step the amount up; opposite of Less."), up: true)
            }
        }
        .sensoryFeedback(.selection, trigger: amount.pad.text)
    }

    private func step(_ symbol: String, _ label: String, up: Bool) -> some View {
        Button { amount.step(up: up, from: base) } label: {
            Image(systemName: symbol).font(.body.weight(.semibold)).foregroundStyle(Color.urAccent)
                .frame(width: 48, height: 48)
                .background(Color.urAccent.opacity(0.12), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        }
        .buttonStyle(.plain)
        .buttonRepeatBehavior(.enabled)
        .accessibilityLabel(Text(label))
    }
}

/// Amounts a tap away, the one that's typed lit.
private struct QuickAmounts: View {
    var amount: PlanAmount
    var choices: [(label: String, value: Int64)]

    var body: some View {
        if !choices.isEmpty {
            ChipRow {
                ForEach(choices, id: \.label) { choice in
                    ChoiceChip(label: choice.label, on: amount.value == choice.value) { amount.pick(choice.value) }
                }
            }
        }
    }
}

/// One of a few choices, each in a capsule that keeps its words whole in every language.
private struct ChoiceChips<Value: Hashable>: View {
    var label: LocalizedStringKey
    var choices: [(value: Value, words: String)]
    @Binding var selection: Value

    var body: some View {
        ChipRow(shows: AnyHashable(selection)) {
            ForEach(choices, id: \.value) { choice in
                ChoiceChip(label: choice.words, on: selection == choice.value) { selection = choice.value }.id(AnyHashable(choice.value))
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text(label))
    }
}

/// Chips on one line, which slides sideways where they don't fit; at accessibility sizes, on as many as they take.
struct ChipRow<Chips: View>: View {
    @Environment(\.dynamicTypeSize) private var typeSize
    /// The one to keep in view: a choice's selected chip.
    var shows: AnyHashable?
    @ViewBuilder var chips: Chips

    var body: some View {
        if typeSize.isAccessibilitySize {
            ReportFlowLayout(spacing: 8, lineSpacing: 8) { chips }
        } else {
            ScrollViewReader { scroller in
                ScrollView(.horizontal) {
                    HStack(spacing: 8) { chips }
                }
                // Margins, not padding: a chip slid into view stops at them too.
                .contentMargins(.horizontal, 16, for: .scrollContent)
                .scrollIndicators(.hidden)
                .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
                .onChange(of: shows, initial: true) { was, now in
                    guard let now else { return }
                    DispatchQueue.main.async { withAnimation(was == now ? nil : .snappy(duration: 0.25)) { scroller.scrollTo(now) } }
                }
            }
            .padding(.horizontal, -16)
        }
    }
}

struct ChoiceChip: View {
    var label: String
    /// What the choice comes to, after its name.
    var figure: String? = nil
    var on: Bool
    var action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                Text(label).font(.subheadline.weight(on ? .semibold : .medium))
                if let figure { Text(amounts: figure).font(.subheadline.weight(.semibold)).monospacedDigit() }
            }
                .lineLimit(1)
                .foregroundStyle(on ? Color.urAccent : Color.primary)
                .padding(.horizontal, 12).frame(minHeight: 34)
                .background(on ? Color.urAccent.opacity(0.14) : Color.cardBackground, in: Capsule())
                .overlay(Capsule().strokeBorder(on ? Color.urAccent : Color.rowSeparator.opacity(0.7), lineWidth: on ? 1.5 : 0.5))
                .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
        .animation(.easeOut(duration: 0.15), value: on)
    }
}

/// A figure going from one amount to another: the old one quiet, an arrow, the new one in bold.
struct PlanChangeLine: View {
    @Environment(BudgetStore.self) private var store
    var title: String
    /// Nil: nothing's changing it.
    var from: Int64?
    var to: Int64

    var body: some View {
        let currency = store.currency
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 8) { Text(title); Spacer(minLength: 8); amounts(currency) }
            VStack(alignment: .leading, spacing: 2) { Text(title); amounts(currency) }
        }
        .accessibilityElement(children: .combine)
    }

    private func amounts(_ currency: String) -> some View {
        HStack(spacing: 5) {
            if let from {
                Text(amounts: money(from, currency)).foregroundStyle(Color.secondary)
                Image(systemName: "arrow.forward").font(.caption2.weight(.semibold)).foregroundStyle(Color.secondary).accessibilityHidden(true)
            }
            Text(amounts: money(to, currency)).fontWeight(.semibold).foregroundStyle(to < 0 ? Color.urNegative : Color.primary)
                .contentTransition(.numericText())
        }
        .monospacedDigit()
        .fixedSize()
        .animation(.smooth(duration: 0.3), value: to)
    }
}

/// What a change being tried does, under the fields: `lead` (what it changes, if the form says it)
/// and the category's Available at the plan's end before and after, with the month it would end
/// short, or the shortfall it covers.
private struct PlanOutcome<Lead: View>: View {
    @Environment(BudgetStore.self) private var store
    var planner: Planner
    var category: String
    var before: Plan
    @ViewBuilder var lead: Lead

    var body: some View {
        let currency = store.currency
        let trying = !planner.trial.isEmpty
        let plan = trying ? planner.plan : before
        let short = plan?.shortfalls[category], was = before.shortfalls[category]
        VStack(alignment: .leading, spacing: 5) {
            lead
            if trying, planner.slow {
                ProgressRow("Working it out…", small: true)
            } else if let now = plan?.end(category) {
                PlanChangeLine(title: String(localized: "Available at the end of \(Dates.shortMonthLabel(now.month))"),
                               from: trying ? before.end(category)?.available : nil, to: now.available)
            }
            if let short {
                Label { Text(amounts: String(localized: "In \(Dates.monthLabel(short.month)), Available would be \(money(short.amount, currency)) short.")) } icon: {
                    Image(systemName: "exclamationmark.triangle.fill")
                }
                .foregroundStyle(Color.urWarning)
            } else if trying, let was {
                Label("That covers the shortfall in \(Dates.monthLabel(was.month)).", systemImage: "checkmark.circle.fill").foregroundStyle(Color.urPositive)
            }
            if trying, let problem = planner.problem { FormErrorView(message: String(localized: "This can't be applied: \(problem)")) }
        }
        .font(.footnote)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .contain)
    }
}

extension PlanOutcome where Lead == EmptyView {
    init(planner: Planner, category: String, before: Plan) { self.init(planner: planner, category: category, before: before) { EmptyView() } }
}
