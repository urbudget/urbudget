import SwiftUI

// The planner's window: a phone's one screen (PlanAheadView.swift), or a wide window's Budget
// calendar with a category's plan over it, what's being changed beside it, and the bar of changes
// not applied yet.
struct PlannerView: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @Environment(\.fold) private var fold
    @State private var planner: Planner
    @State private var span = WindowSpan()
    @State private var size = CGSize.zero
    @State private var asking = false
    @State private var applying = false
    @State private var problem: String?
    @State private var sheet: PlannerSheet?
    /// The category whose target form opens once a phone's editor has gone away.
    @State private var targeting: String?
    /// Closing waits for a phone's change that's on its way to be saved.
    @State private var leaving = false
    /// The month Budget was on, while a target opened from here has it on this one.
    @State private var budgetMonth: String?

    init(request: PlannerRequest, budget: JSON) {
        let current = Dates.currentMonth
        _planner = State(initialValue: Planner(current: current, start: Plan.start(budget, current: current), category: request.category, month: request.month))
    }

    var body: some View {
        let layout = PlanLayout.of(span: span, fold: fold)
        VStack(spacing: 0) {
            Group {
                switch layout {
                case .grid(let split): grid(split)
                case .sides(let split): ahead(split)
                case .page: ahead(nil)
                }
            }
            .toastFloor(cover: true)
            if !planner.draft.isEmpty, !planner.hasty {
                PlannerDraftBar(planner: planner, busy: applying, problem: problem) { Task { await apply() } }
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .animation(.snappy(duration: 0.28), value: planner.draft.isEmpty)
        .measuringSpan($span)
        .onGeometryChange(for: CGSize.self) { $0.size } action: { size = $0 }
        .onChange(of: layout.pocket, initial: true) { _, pocket in planner.lay(pocket: pocket) }
        .background(Color.groupedBackground.ignoresSafeArea())
        .background { PlannerReads(planner: planner) }
        .onAppear { NativeCore.reportingSignal("plan") }
        .lockedWhileSaving(applying)
        .sheet(item: $sheet, onDismiss: backToMonth) { sheet in
            switch sheet {
            case .target(let id):
                CategorySheet(categoryId: id, move: { self.sheet = .move(MoveRequest(category: $0, direction: $1)) }, transactions: { self.sheet = .register($0) }, startRoute: .target)
            case .move(let move): MoveMoneySheet(request: move, summary: store.summary)
            case .register(let target): PlannerRegister(target: target)
            }
        }
        .confirmationDialog("Apply your changes?", isPresented: $asking, titleVisibility: .visible) {
            Button("Apply") { Task { if await apply() { dismiss() } } }.disabled(!planner.applicable)
            Button("Discard", role: .destructive) { planner.discard(); dismiss() }
            Button("Keep planning", role: .cancel) {}
        } message: {
            Text(String(localized: "\(planner.draft.steps.count) changes to the plan aren't applied yet.", locale: .app))
        }
        // A phone's change is saved as soon as the plan with it is worked out, or let go with why it can't be.
        .onChange(of: planner.ready) { _, ready in if ready { Task { if await apply(), leaving { dismiss() } } } }
        .onChange(of: planner.hasty ? planner.problem : nil) { _, why in if let why { refuse(why) } }
        .environment(\.inPlanner, true)
        .overlay { ToastStack() }
    }

    /// A wide window's: the grid, and what's opened from it beside it.
    private func grid(_ split: WideLayout.Split) -> some View {
        ListDetail(split: planner.panel != nil || planner.days != nil ? split : nil) {
            pages
        } detail: {
            if let panel = planner.panel {
                PlannerPanelView(planner: planner, panel: panel, editTarget: editTarget).id(panel.id)
            } else {
                PlanDaysView(planner: planner)
            }
        }
        .animation(.snappy(duration: 0.28), value: planner.panel?.id)
    }

    /// A phone's, over one page or on both sides of a fold, where what's being changed has the far side.
    private func ahead(_ split: WideLayout.Split?) -> some View {
        PlanAheadView(planner: planner, split: split, height: size.height, editTarget: editTarget, close: close)
            .sheet(isPresented: Binding(get: { split == nil && planner.panel != nil }, set: { if !$0, split == nil { planner.cancel() } }), onDismiss: openTarget) {
                PlanAheadSheet(planner: planner, editTarget: editTarget)
            }
    }

    private func refuse(_ why: String) {
        leaving = false
        planner.discard()
        store.showToast(String(localized: "This can't be applied: \(why)"))
    }

    /// The Budget page's target form, on this month: the one whose target it changes from here,
    /// whichever month Budget is on. Budget goes back to its month after.
    private func editTarget(_ category: String) {
        if planner.pocket, planner.panel != nil {
            // A phone's own editor goes away first: one sheet at a time. Beside the year it isn't one.
            let sheet = PlanLayout.of(span: span, fold: fold) == .page
            if sheet { targeting = category }
            planner.cancel()
            if sheet { return }
        }
        guard store.month != planner.current else { return sheet = .target(category) }
        budgetMonth = store.month
        store.selectMonth(planner.current)
        store.afterPending { sheet = .target(category) }
    }

    private func openTarget() {
        guard let category = targeting else { return }
        targeting = nil
        editTarget(category)
    }

    private func backToMonth() {
        guard sheet == nil, let month = budgetMonth else { return }
        budgetMonth = nil
        store.selectMonth(month)
    }

    private var pages: some View {
        @Bindable var planner = planner
        return NavigationStack(path: $planner.path) {
            BudgetCalendarView(planner: planner)
                .navigationTitle("Plan ahead")
                .inlineTitle()
                .toolbar { ToolbarItem(placement: .leadingBar) { closeButton } }
                .navigationDestination(for: PlannerPage.self) { page in
                    switch page {
                    case .category(let id):
                        CategoryPlanView(planner: planner, categoryId: id, editTarget: editTarget)
                            .id(id)
                            .navigationTitle(store.budget?.row("categories", id: id)?.text("name") ?? "")
                            .inlineTitle()
                            .toolbar {
                                ToolbarItem(placement: .principal) { PlannerCategoryMenu(planner: planner, category: id) }
                                ToolbarItem(placement: .trailingBar) { closeButton }
                            }
                    }
                }
        }
    }

    private var closeButton: some View {
        Button(action: close) { Image(systemName: "xmark") }.accessibilityLabel(Text("Close"))
    }

    private func close() {
        if planner.pocket { planner.cancel() } else { planner.keep() }
        if planner.draft.isEmpty { dismiss() } else if planner.hasty { leaving = true } else { asking = true }
    }

    /// Saves every change as one edit, with one Undo.
    @discardableResult private func apply() async -> Bool {
        guard planner.applicable, let plan = planner.steady, !applying else { return false }
        // It comes to what's saved already.
        if plan.steps.isEmpty { planner.discard(); return true }
        applying = true
        problem = nil
        defer { applying = false }
        let names = names(planner.draft.categories), budget = store.budget
        // A phone's one change is said itself.
        let quick = planner.hasty ? planner.draft.edits.first?.words(store.currency) { budget?.row("categories", id: $0)?.text("name") ?? "" } : nil
        do {
            try await store.committing(plan.steps.map { ($0.text("method"), $0["params"]) })
            planner.applied()
            store.showToast(quick.map(Money.unbroken) ?? (names.count == 1 ? String(localized: "Applied the plan's changes to \(names[0]).")
                : String(localized: "Applied the plan's changes to \(names.count) categories.", locale: .app)), undo: true)
            return true
        } catch {
            if planner.hasty { refuse(error.localizedDescription) } else { problem = error.localizedDescription }
            return false
        }
    }

    private func names(_ ids: [String]) -> [String] { ids.compactMap { store.budget?.row("categories", id: $0)?.text("name") } }
}

extension View {
    /// Opens the planner over the whole window, for what `request` asks for.
    func planner(_ request: Binding<PlannerRequest?>) -> some View { modifier(PlannerCover(request: request)) }
}

private struct PlannerCover: ViewModifier {
    @Environment(BudgetStore.self) private var store
    @Binding var request: PlannerRequest?

    func body(content: Content) -> some View {
        content.fullScreenCover(item: $request) { request in
            if let budget = store.budget { PlannerView(request: request, budget: budget).scrollIndicators(.hidden) }
        }
    }
}

private enum PlannerSheet: Identifiable {
    case target(String)
    case move(MoveRequest)
    case register(RegisterTarget)

    var id: String {
        switch self {
        case .target(let id): "target:\(id)"
        case .move(let move): "move:\(move.category):\(move.direction)"
        case .register(let target): "register:\(target.category)"
        }
    }
}

/// A category's transactions, opened from its sheet over the planner.
private struct PlannerRegister: View {
    @Environment(\.dismiss) private var dismiss
    var target: RegisterTarget

    var body: some View {
        NavigationStack {
            TransactionsList(target: target)
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Close") { dismiss() } } }
        }
    }
}

extension EnvironmentValues {
    /// Inside the planner: a category's sheet opened from there doesn't offer its plan again.
    @Entry var inPlanner = false
}

/// The plan page's title: the category, a tap away from any other with a plan, and the ones
/// before and after it.
struct PlannerCategoryMenu: View {
    @Environment(BudgetStore.self) private var store
    var planner: Planner
    var category: String

    var body: some View {
        let groups = orderedGroups(store.budget ?? .null) { Plan.has($0) || $0.text("id") == category }
        let order = groups.flatMap(\.categories).map { $0.text("id") }
        let at = order.firstIndex(of: category)
        HStack(spacing: 2) {
            step("chevron.backward", "Previous category", at.flatMap { $0 > 0 ? order[$0 - 1] : nil })
            Menu {
                Picker("Category", selection: Binding(get: { category }, set: { planner.turn(to: $0) })) {
                    ForEach(groups, id: \.name) { group in
                        Section(group.name) { ForEach(group.categories, id: \.planId) { Text($0.text("name")).tag($0.text("id")) } }
                    }
                }
                .pickerStyle(.inline)
            } label: {
                HStack(spacing: 4) {
                    Text(store.budget?.row("categories", id: category)?.text("name") ?? "").font(.headline).lineLimit(1).minimumScaleFactor(0.75)
                    Image(systemName: "chevron.down").font(.caption2.weight(.bold)).foregroundStyle(Color.secondary)
                }
                .foregroundStyle(Color.primary)
                .contentShape(Rectangle())
            }
            .accessibilityLabel(Text("Plan for \(store.budget?.row("categories", id: category)?.text("name") ?? "")"))
            .accessibilityAddTraits(.isHeader)
            step("chevron.forward", "Next category", at.flatMap { order.indices.contains($0 + 1) ? order[$0 + 1] : nil })
        }
    }

    private func step(_ symbol: String, _ label: LocalizedStringKey, _ to: String?) -> some View {
        Button { if let to { planner.turn(to: to) } } label: {
            Image(systemName: symbol).font(.subheadline.weight(.semibold)).frame(width: 34, height: 40).contentShape(Rectangle())
        }
        .disabled(to == nil)
        .accessibilityLabel(Text(label))
    }
}

extension JSON {
    var planId: String { text("id") }
}

/// The changes made and not applied yet: how many, for which categories, and what to do with them.
private struct PlannerDraftBar: View {
    @Environment(BudgetStore.self) private var store
    var planner: Planner
    var busy: Bool
    var problem: String?
    var apply: () -> Void
    /// When it came up: under the finger that just pressed the panel's Done, whose second tap (a
    /// double tap) isn't one on Apply or Discard.
    @State private var shown = Date.distantFuture

    private func meant(_ action: () -> Void) { if shown.timeIntervalSinceNow < -0.6 { action() } }

    var body: some View {
        let count = planner.draft.steps.count
        let names = planner.draft.categories.compactMap { store.budget?.row("categories", id: $0)?.text("name") }
        let why = planner.trial.isEmpty ? planner.problem ?? problem : problem
        VStack(alignment: .leading, spacing: 10) {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 12) { words(count, names); Spacer(minLength: 12); buttons }.frame(minWidth: 560)
                VStack(alignment: .leading, spacing: 10) { words(count, names); buttons }
            }
            if let why { FormErrorView(message: String(localized: "This can't be applied: \(why)")) }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.cardBackground.ignoresSafeArea(edges: .bottom))
        .overlay(alignment: .top) { Hairline() }
        .onAppear { shown = .now }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text("Changes not applied yet"))
    }

    private func words(_ count: Int, _ names: [String]) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 7) {
                ChangedKey().frame(width: 15, height: 13).accessibilityHidden(true)
                Text(String(localized: "\(count) changes not applied yet", locale: .app)).font(.subheadline.weight(.semibold)).contentTransition(.numericText())
            }
            Text(AppLanguage.list(names)).font(.footnote).foregroundStyle(Color.secondary).lineLimit(1)
        }
        .animation(.snappy, value: count)
    }

    private var buttons: some View {
        HStack(spacing: 10) {
            Button { meant(planner.takeBack) } label: { Image(systemName: "arrow.uturn.backward").fontWeight(.semibold).frame(minWidth: 24, minHeight: 22) }
                .buttonStyle(.bordered)
                .accessibilityLabel(Text("Take back the last one"))
            Button { meant(planner.discard) } label: { Text("Discard").frame(maxWidth: .infinity) }.buttonStyle(.bordered)
            Button { meant(apply) } label: { Text("Apply").fontWeight(.semibold).frame(maxWidth: .infinity) }.buttonStyle(.borderedProminent).disabled(!planner.applicable)
        }
        .lineLimit(1)
        .buttonBorderShape(.capsule)
        .controlSize(.regular)
        .disabled(busy)
    }
}
