import SwiftUI

/// The pages a category's sheet leads to; a long press on a category can open one directly. The
/// target's page leads on to a change ahead's (by its month) and a new change's (Request 59).
enum CategoryRoute: Hashable { case target, details, delete, history, subcategories, targetChange(String), newTargetChange }

/// The engine request for a Quick assign option over the given (default: every visible) categories.
func quickAssignParams(_ budget: JSON, month: String, mode: String, categories: [String]? = nil, limit: Bool = true) -> JSON {
    // The day too: a preview kept past midnight is refused at apply, since a loan minimum can fall
    // due overnight (funding.rs).
    let today = Dates.today
    let reference = String(today.prefix(7))
    let ids = categories ?? budget.rows("categories").filter { !$0.flag("hidden") }.map { $0.text("id") }
    return ["action": ["type": "autoAssign", "month": .string(month), "mode": .string(mode), "categories": JSON(ids),
                       "limitToAvailable": .bool(limit), "expectedAsOfMonth": .string(reference), "expectedAsOfDate": .string(today)],
            "asOfMonth": .string(reference)]
}

/// The sheets a category's sheet opens over itself, kept out of its body. There, each was a new
/// sheet to SwiftUI every time the body ran (what a sheet shows read the page's state), and a
/// change of the page's own height made in the same update was lost: the keypad came up with the
/// sheet still at half height, over the amount being typed. Here they change only with the
/// category.
private struct CategorySheetOpens: ViewModifier {
    @Environment(BudgetStore.self) private var store
    var categoryId: String
    @Binding var noting: Bool
    @Binding var lesson: GuideLessonRequest?
    @Binding var paying: String?
    @Binding var loanFor: String?

    func body(content: Content) -> some View {
        content
            .sheet(isPresented: $noting) { NoteEditor(categoryId: categoryId) }
            .sheet(item: $lesson) { GuideLesson(lesson: $0.lesson, ending: .done, amount: { money($0, store.currency) }) }
            .sheet(item: Binding(get: { paying.map { IdentifiedText(value: $0) } }, set: { paying = $0?.value })) { CardPaymentSheet(accountId: $0.value) }
            .sheet(item: Binding(get: { loanFor.map { IdentifiedText(value: $0) } }, set: { loanFor = $0?.value })) { loan in LoanEditor(opening: loan.value, budget: store.budget) }
    }
}

/// Assigned as it's typed on the keypad. Only this reads the keypad's text, so a key draws this
/// figure again and not the sheet around it.
private struct AssignedBeingTyped: View {
    var pad: PadState
    var currency: String

    var body: some View {
        // Hidden amounts (AmountPrivacy): the figure it opened with shows once the keypad is up to
        // change it (`PadState.revealed`), as every keypad amount does; what's typed always shows.
        let masked = AmountPrivacy.shared.hidden && pad.fresh && !pad.revealed && (pad.cents ?? 0) != 0
        Text(pad.isSum ? AppLanguage.leftToRight(pad.display) : masked ? AmountPrivacy.mask : Money.exact(pad.cents ?? 0, currency: currency))
            .font(.title3.weight(.heavy)).monospacedDigit().foregroundStyle(Color.urAccent)
            .accessibilityLabel(masked ? Text("Amount hidden") : Text(verbatim: pad.isSum ? pad.display : Money.exact(pad.cents ?? 0, currency: currency)))
    }
}

/// A category's details, as a sheet: what's available and why, Assigned edited on the keypad (with
/// YNAB's per-category shortcuts), this month's moves, the note, and its other editors a step in.
struct CategorySheet: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    /// The category shown; the arrows step to the one before or after it on Budget.
    @State private var categoryId: String
    /// Moves money for a category, "to" or "from" it.
    var move: (_ category: String, _ direction: String) -> Void
    var transactions: (RegisterTarget) -> Void
    var startRoute: CategoryRoute?
    /// Beside the budget on a wide window, not a sheet: closes the pane.
    var close: (() -> Void)?
    /// Beside the budget: says which category is shown, as the arrows step through them, so the
    /// budget can mark its row.
    var shows: ((String) -> Void)?

    /// `assigning`: what's assigned to the category this month, to open on the keypad with that
    /// amount on it (a tap on a row's Assigned); none opens on the details.
    init(categoryId: String, assigning: Int64? = nil, move: @escaping (_ category: String, _ direction: String) -> Void,
         transactions: @escaping (RegisterTarget) -> Void, startRoute: CategoryRoute? = nil,
         close: (() -> Void)? = nil, shows: ((String) -> Void)? = nil) {
        _categoryId = State(initialValue: categoryId)
        // On the keypad from the first frame. Opened on the details and turned to the keypad as
        // it appeared, the sheet was built twice over, and grew from half height on its way up.
        _editingAssigned = State(initialValue: assigning != nil)
        _pad = State(initialValue: PadState(assigning))
        self.move = move
        self.transactions = transactions
        self.startRoute = startRoute
        // On its page from the first frame, so the sheet opens at that page's height.
        _route = State(initialValue: startRoute.map { [$0] } ?? [])
        self.close = close
        self.shows = shows
    }

    /// Closes the category: its sheet, or its pane beside the budget.
    private func leave() {
        if let close { close() } else { dismiss() }
    }

    /// After one of its editors has saved: a sheet closes; beside the budget the category stays,
    /// with what was just changed.
    private func finished() {
        if close != nil { route = [] } else { dismiss() }
    }

    /// Back a page, after a page of the target's has saved.
    private func back() {
        if !route.isEmpty { route.removeLast() }
    }

    @State private var asking: AssistantRequest?
    @State private var planning: PlannerRequest?
    @Environment(\.inPlanner) private var inPlanner
    @State private var editingAssigned = false
    @State private var pad = PadState(nil)
    /// What the per-category Quick assign options would set Assigned to, kept per category and
    /// month, so the keypad opens with its chips; they come in together, once all are worked out,
    /// rather than one chip at a time each pushing the rest along.
    @State private var suggestions = Loaded<[String: Int64]>()
    /// The engine's quote for today of each loan this category pays (loanSummary), so its "Still
    /// owed" is the figure the loan's own screens show (A6-F8).
    @State private var loanQuotes = Loaded<[String: JSON]>()
    /// This month's moves, the engine's (`categoryMoves`).
    @State private var moves = Loaded<[MoveLine]>()
    /// The month's target in words ("Set aside every 2 weeks"), the engine's (`targetFields`).
    @State private var targetWords = Loaded<String>()
    private struct SuggestionScope: Hashable {
        var category: String
        var month: String
    }
    @State private var error: String?
    @State private var route: [CategoryRoute] = []
    @State private var noting = false
    @State private var paying: String?
    @State private var loanFor: String?
    /// How this category's Available adds up, for the month shown (GuideLearn.swift).
    @State private var explanation: GuideExplanation?
    @State private var lesson: GuideLessonRequest?
    /// The target form's tour, drawn over the whole sheet, its bar included, while the form shows.
    @State private var targetTour = GuideFormTour("target")

    private var category: JSON? { store.budget?.row("categories", id: categoryId) }
    private var total: JSON? { store.summary?.rows("categories").first { $0.text("id") == categoryId } }

    var body: some View {
        NavigationStack(path: $route) {
            Group {
                if let category { details(category) } else {
                    ContentUnavailableView("This category was deleted", systemImage: "trash")
                        // The way out, as the details have it: beside the budget there's no sheet to swipe away.
                        .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Close") { leave() } } }
                }
            }
            .navigationDestination(for: CategoryRoute.self) { route in
                switch route {
                case .target:
                    // A linked loan goal's target is its plan, edited in the planner (funding.rs).
                    if let category, EffectiveTarget.linked(category: category, summary: total) {
                        LinkedTargetPage(category: category) { loanFor = LoanEditor.planOf($0) }
                    } else {
                        // The version in effect in the month shown: a change from an earlier month, or its own.
                        // Another month (beside the budget, the month can change under it) opens its own.
                        TargetEditor(categoryId: categoryId, page: .shown(from: category.flatMap { TargetChanges.inEffect($0, row: total).from })) { finished() }
                            .id(store.month)
                    }
                // A change's page goes back to the target's, where the changes ahead are listed.
                case .targetChange(let from): TargetEditor(categoryId: categoryId, page: .change(from)) { back() }
                case .newTargetChange: TargetEditor(categoryId: categoryId, page: .new) { back() }
                case .details: CategoryDetailsEditor(categoryId: categoryId) { finished() }
                case .delete: DeleteCategoryView(categoryId: categoryId) { leave() }
                case .history: MovesView(categoryId: categoryId)
                case .subcategories: SubcategoriesView(categoryId: categoryId)
                }
            }
        }
        .planner($planning)
        .environment(targetTour)
        .overlay { GuideFormTourLayer(tour: targetTour) }
        .onChange(of: route) { _, route in if !route.contains(.target) { targetTour.end() } }
        .onDisappear { targetTour.end() }
        // A page opened from the sheet (the target, the name and note) is a form, and has the full height.
        .sheetDetents(editingAssigned || !route.isEmpty ? [.large] : [.medium, .large])
        .presentationDragIndicator(.visible)
        .loadPage("category.suggestions", scope: SuggestionScope(category: categoryId, month: store.month),
                  version: "\(store.version)|\(editingAssigned)", into: $suggestions) { [categoryId, editingAssigned] in
            try await loadSuggestions(categoryId, editing: editingAssigned)
        }
        .loadPage("category.loans", scope: categoryId, version: DayVersion(store.version), into: $loanQuotes) { [categoryId] in
            await loadLoanQuotes(categoryId)
        }
        .loadPage("category.moves", scope: SuggestionScope(category: categoryId, month: store.month), version: store.version,
                  into: $moves) { [categoryId, month = store.month] in
            try await categoryMoves(store, category: categoryId, month: month)
        }
        // The version in effect in the month shown, as a new change from that month would read it.
        .loadPage("category.targetWords", scope: SuggestionScope(category: categoryId, month: store.month), version: store.version,
                  into: $targetWords) { [categoryId, month = store.month] in
            guard let category, TargetChanges.forMonth(category, row: total).long("target") > 0 else { throw CancellationError() }
            let read = try await store.targetFields(category: categoryId, from: month, newChange: true)
            return TargetFields.say(read.words, currency: store.currency)
        }
        .modifier(CategorySheetOpens(categoryId: categoryId, noting: $noting, lesson: $lesson, paying: $paying, loanFor: $loanFor))
        // Whether a card payment's card takes a payment from here.
        .task(id: store.version) { await AccountsKeep.shared.load(store) }
        .task(id: "\(store.version)|\(store.month)|\(categoryId)") {
            let next = await Guide.explain(store, ["kind": "category", "id": .string(categoryId)])
            guard !Task.isCancelled else { return }
            // Another category's sum goes at once; this one's new figures move in.
            if next?.categoryId != explanation?.categoryId { explanation = next } else if next != explanation { withAnimation(.snappy) { explanation = next } }
        }
        .assistant($asking)
        .sensoryFeedback(.selection, trigger: categoryId)
        .onChange(of: categoryId) { _, id in shows?(id) }
        // The amount is the draft's own to read: read here, every key would work the sheet out again.
        .retainingEditorDraft("assignment", values: ["categoryId": .string(categoryId), "month": .string(store.month)],
                              amount: "expression", on: pad, enabled: editingAssigned)
        // Beside the budget the month can change under an open keypad: its amount was the last
        // month's, and Assign would save it into this one. It closes, as on another category.
        .onChange(of: store.month) { _, _ in
            editingAssigned = false
            error = nil
        }
    }

    /// The categories before and after this one, in Budget's order.
    private var neighbours: (previous: String?, next: String?) {
        guard let budget = store.budget else { return (nil, nil) }
        let ids = orderedGroups(budget) { !$0.flag("hidden") || $0.text("id") == categoryId }.flatMap(\.categories).map { $0.text("id") }
        guard let index = ids.firstIndex(of: categoryId) else { return (nil, nil) }
        return (index > 0 ? ids[index - 1] : nil, index + 1 < ids.count ? ids[index + 1] : nil)
    }

    private func show(_ id: String) {
        editingAssigned = false
        error = nil
        withAnimation(.snappy) { categoryId = id }
    }

    /// A name longer than the bar between Close and the three buttons shows in full (on the
    /// narrowest phone, about a dozen letters fit).
    static func longName(_ name: String) -> Bool { name.count > 12 }

    /// A loan payoff plan's symbol: a balance coming down, not the target's.
    static let planSymbol = "chart.line.downtrend.xyaxis"

    /// The loan whose plan is this category's target, when it is linked to just one that exists.
    private func soleLinkedLoan(_ category: JSON) -> String? {
        guard EffectiveTarget.linked(category: category, summary: total) else { return nil }
        let ids = EffectiveTarget.loanIds(category).filter { store.budget?.row("accounts", id: $0) != nil }
        return ids.count == 1 ? ids[0] : nil
    }

    /// The loans this category pays, with each loan's account, as the desktop's inspector lists them.
    private var loans: [(terms: JSON, account: JSON)] {
        guard let budget = store.budget else { return [] }
        return budget.rows("loans").filter { $0.text("categoryId") == categoryId }.compactMap { terms in
            budget.row("accounts", id: terms.text("accountId")).map { (terms, $0) }
        }
    }

    /// Each loan the category pays, as the engine quotes it today; none for a category that pays no loan.
    private func loadLoanQuotes(_ categoryId: String) async -> [String: JSON] {
        let ids = (store.budget?.rows("loans") ?? []).filter { $0.text("categoryId") == categoryId }.map { $0.text("accountId") }
        var found: [String: JSON] = [:]
        for id in ids {
            guard let quote = try? await store.query("loanSummary", LoanQuote.ask(id)) else { continue }
            guard !Task.isCancelled else { return found }
            found[id] = quote
        }
        return found
    }

    @ViewBuilder private func loanSection(_ terms: JSON, _ account: JSON, _ category: JSON, _ currency: String) -> some View {
        let id = account.text("id")
        let balance = store.summary?.rows("accounts").first { $0.text("id") == id }?.long("balance") ?? account.long("openingBalance")
        let quote = loanQuotes.value?[id]
        let owed = max(0, LoanQuote.owed(quote, balance: balance))
        let plan = LoanQuote.plan(store.budget, id)
        // A plan's monthly amount is the payment (brief 06); the loan's terms' otherwise.
        let payment = plan?.long("acceptedMonthly") ?? terms.long("monthlyPayment")
        Section {
            ValueRow(title: String(localized: "Still owed"), value: money(owed, currency), subtitle: LoanQuote.owedIncludes(quote, currency))
            ValueRow(title: String(localized: "Monthly payment"), value: money(payment, currency))
            Button { loanFor = id } label: { Label("Loan details & payoff", systemImage: "percent") }
            if category["goal"].text("goal_type") == "LOAN" || plan != nil {
                // A linked goal's target is the plan, and a plan saved without category funding is
                // still the plan (A5-07; LoanHeader.tsx): edit the plan, never replace it with a payment target.
                // The target's own row edits a sole linked loan's plan, so it isn't offered twice.
                if owed > 0 && soleLinkedLoan(category) != id {
                    Button { loanFor = LoanEditor.planOf(id) } label: { Label("Edit plan", systemImage: Self.planSymbol) }
                }
            } else if store.supportsPlans && owed > 0 {
                // A plan's own symbol: the target rows have the target's.
                Button { loanFor = LoanEditor.planOf(id) } label: { Label("Set up payoff plan", systemImage: Self.planSymbol) }
            }
            // Offered while the loan's saved payment isn't already this category's monthly debt
            // payment target, and no plan or linked goal sets its target (the quote's).
            if quote?.flag("offersPaymentTarget") == true {
                Button {
                    let name = category.text("name")
                    let toast = String(localized: "Set \(name)'s target to the \(money(payment, currency)) \(account.text("name")) payment.")
                    // The engine makes it a monthly debt payment target of the saved payment (target_changes.rs
                    // `payment_target`): a target that had none starts in the month shown; a plain amount
                    // keeps having no start.
                    store.workflow(["type": "setTarget", "categoryId": .string(categoryId),
                                    "loanPayment": ["accountId": .string(id), "month": .string(store.month)]]) {
                        store.showToast(toast, undo: true)
                    }
                } label: { Label("Use this payment as the target", systemImage: "target") }
            }
        } header: {
            Text("Pays \(account.text("name"))")
        }
    }

    private func beginAssigning() {
        pad.set(total?.long("assigned") ?? 0)
        editingAssigned = true
    }

    /// The suggestions, worked out only while the keypad is open.
    private func loadSuggestions(_ categoryId: String, editing: Bool) async throws -> [String: Int64] {
        guard editing, let budget = store.budget else { throw CancellationError() }
        let month = store.month
        var found: [String: Int64] = [:]
        // What each option would leave assigned here (quick_assign.rs `autoAssignPreview`); one that
        // changes nothing offers nothing.
        for mode in ["assignedLastMonth", "spentLastMonth", "averageAssigned", "averageSpent"] {
            let params = quickAssignReadParams(budget, month: month, mode: mode, categories: [categoryId], limit: false)
            let preview = try? await store.query("autoAssignPreview", params)
            try Task.checkCancellation()
            if let change = preview?.rows("changes").first(where: { $0.text("id") == categoryId }) {
                found[mode] = change.long("after")
            }
        }
        // Underfunded kept to the money there is, beside "Needed", which isn't (F08).
        let limited = try? await store.query("underfundedPreview", QuickAssignLimit.previewParams(month: month, categories: [categoryId], limit: true))
        try Task.checkCancellation()
        if let limited {
            found["onlyAvailable"] = limited.long("assigned")
            found["onlyAvailableNeed"] = limited.long("neededBefore")
        }
        return found
    }

    private func details(_ category: JSON) -> some View {
        let currency = store.currency
        let month = store.month
        let state = CategoryStatus(summary: total)
        let assigned = total?.long("assigned") ?? 0
        let available = total?.long("available") ?? 0
        let payment = !category.text("paymentAccountId").isEmpty
        // The month's target: a change from an earlier month when one applies (Request 59).
        let monthTarget = TargetChanges.forMonth(category, row: total)
        let target = monthTarget.long("target")
        let moves = self.moves.value ?? []
        let colors = StatusColors(state.status)
        let (from, through) = Dates.monthBounds(month)
        return AppList {
            Section {
                VStack(spacing: 4) {
                    // Beside the budget the bar has no room for a title, so the name leads here; so
                    // does a long name, which the bar between its buttons would cut ("Student & P…").
                    if close != nil || Self.longName(category.text("name")) {
                        Text(category.text("name")).font(.title3.weight(.semibold)).multilineTextAlignment(.center).padding(.bottom, 4)
                            .accessibilityAddTraits(.isHeader)
                    }
                    Text(amounts: money(available, currency))
                        .font(.system(size: 32, weight: .heavy)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.6)
                        .foregroundStyle(state.status == "zero" ? .primary : colors.ink)
                        .lineLimit(1).minimumScaleFactor(0.5)
                        // What an assignment leaves rolls in, with the sheet staying open on it.
                        .contentTransition(.numericText(value: Double(available)))
                        // Another category's figure is another figure: it doesn't roll out of the
                        // last one's (rolling digits are drawn frame by frame on the main thread).
                        .id(categoryId)
                    Text(state.status == "negative" ? "Overspent" : state.status == "credit" ? "Overspent on a card" : payment ? "Set aside for the card" : "Available")
                        .foregroundStyle(Color.secondary)
                    // Every kind of the engine's words shows here, "Funded" and "Fully spent" too.
                    if let line = state.line {
                        Text(amounts: line.words(currency: currency, monthFirst: store.monthFirst))
                            .font(.subheadline.weight(.semibold)).multilineTextAlignment(.center)
                            .foregroundStyle(line.kind == "needed" ? Color.urWarning
                                             : line.kind == "eventually" || line.kind == "moreThanNeeded" ? .secondary : Color.urPositive)
                            .padding(.top, 4)
                    }
                    if let progress = state.progress {
                        Text("Target \(progress)% funded").font(.footnote).foregroundStyle(.secondary).padding(.top, 4)
                        if progress < 100, let period = total?["targetPeriod"], period.isObject {
                            let funded = money(period.long("funded"), currency)
                            let amount = money(period.long("total"), currency)
                            Text(amounts: String(localized: "\(funded) of \(amount)")).font(.subheadline).monospacedDigit().multilineTextAlignment(.center)
                        }
                        TargetBar(progress: progress, status: state.status, optionalBalance: state.eventually > 0)
                            .frame(maxWidth: 220).accessibilityHidden(true)
                    }
                    targetControls(category, target: target)
                }
                .frame(maxWidth: .infinity)
                .listRowBackground(Color.clear)
            }
            Section {
                ValueRow(title: String(localized: "Carried from last month"), value: money(total?.long("carried") ?? 0, currency))
                Button {
                    if !editingAssigned { beginAssigning() }
                } label: {
                    HStack {
                        Text("Assigned in \(Dates.shortMonthLabel(month))").foregroundStyle(Color.primary)
                        Spacer()
                        if editingAssigned {
                            AssignedBeingTyped(pad: pad, currency: currency)
                        } else {
                            Text(amounts: money(assigned, currency)).monospacedDigit().foregroundStyle(Color.urAccent)
                                .contentTransition(.numericText(value: Double(assigned)))
                                .id(categoryId)
                            Image(systemName: "pencil").foregroundStyle(Color.urAccent)
                        }
                    }
                }
                .listRowBackground(editingAssigned ? Color.urAccent.opacity(0.12) : Color.cardBackground)
                // A card payment's activity is the card's own register for the month.
                Button {
                    transactions(payment ? RegisterTarget(account: category.text("paymentAccountId"), from: from, through: through)
                                         : RegisterTarget(category: categoryId, from: from, through: through))
                } label: {
                    HStack {
                        ValueRow(title: String(localized: "Activity"), value: money(total?.long("activity") ?? 0, currency))
                        Image(systemName: "chevron.forward").font(.footnote.weight(.semibold)).foregroundStyle(Color.urTertiary)
                    }
                    .foregroundStyle(Color.primary)
                }
                if let upcoming = total?.long("upcoming"), upcoming > 0 {
                    ValueRow(title: String(localized: "Upcoming"), value: money(upcoming, currency), subtitle: String(localized: "Scheduled this month"))
                }
                if let linked = EffectiveTarget.of(total) {
                    LinkedTargetRows(target: linked, currency: currency)
                } else if target > 0 {
                    NavigationLink(value: CategoryRoute.target) {
                        ValueRow(title: String(localized: "Target"), value: money(target, currency), subtitle: targetWords.value)
                    }
                }
            }
            // Request 35: this month's Spending by subcategory, beside Activity (which stays as the budget counts it).
            if !editingAssigned && !payment && SubcategoryChoice.has(store.subcategories, parent: categoryId) {
                ActivitySpendingSection(categoryId: categoryId, month: month) { choice in
                    transactions(RegisterTarget(category: categoryId, from: from, through: through, subcategory: choice.key))
                }
            }
            if let error { FormErrorView(message: error) }
            if editingAssigned {
                Section {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            // The row's Needed (the engine's `stillNeeded`, overspending included); a card
                            // payment's only once the engine says the card needs money (its own `needed`), as on Android.
                            let needed = state.needed
                            if needed > 0, !payment || (total?.long("needed") ?? 0) > 0 {
                                chip(String(localized: "Needed \(plus(needed, currency))")) { pad.set(assigned + needed) }
                                // Less than it needs is all Unassigned can spare: that, as a choice of its own
                                // (never on a card payment, as on Android).
                                if !payment, let part = suggestions.value?["onlyAvailable"], part > 0, part < suggestions.value?["onlyAvailableNeed"] ?? 0 {
                                    chip(String(localized: "Only available money \(plus(part, currency))")) { pad.set(assigned + part) }
                                        .heldStill(suggestions.held)
                                }
                            }
                            if available < 0 { chip(String(localized: "Overspent \(plus(-available, currency))")) { pad.set(assigned - available) } }
                            ForEach(["assignedLastMonth", "spentLastMonth", "averageAssigned", "averageSpent"], id: \.self) { mode in
                                if let value = suggestions.value?[mode], value != assigned {
                                    chip(suggestion(mode, money(value, currency))) { pad.set(value) }
                                        .heldStill(suggestions.held)
                                }
                            }
                            Button("Cancel") { editingAssigned = false; error = nil }.buttonStyle(.borderless).foregroundStyle(Color.secondary)
                        }
                    }
                    .listRowInsets(EdgeInsets(top: 8, leading: 12, bottom: 8, trailing: 12))
                }
            } else {
                Section {
                    // Only an open card in the budget takes a payment (the engine's `cardDestination`).
                    if payment, AccountsKeep.shared.latest(store)?.account(category.text("paymentAccountId"))?.cardDestination == true {
                        Button { paying = category.text("paymentAccountId") } label: { Label("Make a payment", systemImage: "creditcard") }
                            .fontWeight(.semibold)
                    }
                    Button { move(categoryId, available < 0 ? "from" : "to") } label: {
                        Label("Move money", systemImage: "arrow.left.arrow.right")
                    }
                    // A target is edited in its own section above; without one, this makes it.
                    if !hasTarget(category, target: target) {
                        NavigationLink(value: CategoryRoute.target) { Label("Create target", systemImage: "target") }
                    }
                    // Its months ahead (Request 72), but not over the planner it was opened from.
                    if !inPlanner, Plan.has(category) {
                        Button { planning = PlannerRequest(category: categoryId, month: store.month) } label: { Label("Open its plan", systemImage: "calendar") }
                    }
                }
                // Covering is the Cover overspending button above, so the sum's own is left out.
                if let explanation, explanation.categoryId == categoryId {
                    GuideExplainSection(explanation: explanation, skip: ["cover"], act: { action in
                        switch action.kind {
                        case "fund": beginAssigning()
                        case "cover": move(categoryId, "from")
                        default: break
                        }
                    }, learn: { lesson = GuideLessonRequest(lesson: $0) })
                }
                ForEach(loans, id: \.account.idText) { loan in loanSection(loan.terms, loan.account, category, currency) }
                Section("Note") {
                    Button { noting = true } label: {
                        Text(category.text("note").isEmpty ? String(localized: "Add a note") : category.text("note"))
                            .foregroundStyle(category.text("note").isEmpty ? Color.urAccent : .primary)
                            .lineLimit(4)
                    }
                }
                if store.supportsPlans { SubcategoriesSection(categoryId: categoryId) }
                if !moves.isEmpty {
                    Section("Moves this month") {
                        ForEach(moves.suffix(5)) { line in moveRow(line, currency) }
                        if moves.count > 5 { NavigationLink("Show all \(moves.count)", value: CategoryRoute.history) }
                    }
                    .heldStill(self.moves.held)
                }
            }
        }
        .groupedList()
        .tightTop()
        // Beside the budget the name leads the page itself (the bar there often has no room for it).
        .navigationTitle(close == nil && !Self.longName(category.text("name")) ? category.text("name") : "")
        .inlineTitle()
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Close") { leave() } }
            ToolbarItemGroup(placement: .primaryAction) {
                let neighbours = neighbours
                Button { neighbours.previous.map(show) } label: { Image(systemName: "chevron.up") }
                    .disabled(neighbours.previous == nil)
                    .keyboardShortcut(.upArrow, modifiers: .command)
                    .accessibilityLabel("Previous category")
                Button { neighbours.next.map(show) } label: { Image(systemName: "chevron.down") }
                    .disabled(neighbours.next == nil)
                    .keyboardShortcut(.downArrow, modifiers: .command)
                    .accessibilityLabel("Next category")
                menu(category, payment: payment)
            }
        }
        .safeAreaInset(edge: .bottom) {
            if editingAssigned {
                AmountKeypad(pad: pad, doneLabel: String(localized: "Assign")) {
                    guard let cents = pad.cents else { error = String(localized: "Finish the sum before saving."); return }
                    // The sheet stays open on the new figures, as the desktop's inspector does. By
                    // the time the assignment is saved the sheet may be on another category, with
                    // that one's keypad open: only the keypad this came from is closed.
                    let assigning = categoryId
                    store.assign(category: assigning, amount: cents) {
                        guard categoryId == assigning else { return }
                        editingAssigned = false; error = nil
                    }
                }
                .transition(.move(edge: .bottom))
            }
        }
        .animation(.snappy(duration: 0.25), value: editingAssigned)
    }

    /// Whether the month has a target to show and edit: an amount, a goal, or a linked loan's plan.
    private func hasTarget(_ category: JSON, target: Int64) -> Bool {
        target > 0 || category["goal"].isObject || EffectiveTarget.linked(category: category, summary: total)
    }

    /// Under the target's progress, in sight as soon as the sheet opens: whether it's snoozed and
    /// until when, and what can be done with it. The buttons step aside while an amount is typed.
    @ViewBuilder private func targetControls(_ category: JSON, target: Int64) -> some View {
        if hasTarget(category, target: target) {
            if let until = total?.text("snoozedUntil"), !until.isEmpty {
                SnoozedPill(until: until, loan: EffectiveTarget.of(total) != nil, bills: total?.text("status") == "underfunded").padding(.top, 8)
            }
            if !editingAssigned {
                TargetButtons(edit: editTarget(category), snooze: Snooze.isOn(total).map { on in
                    (Snooze.label(total, short: true), on, { Snooze.toggle(store, category: category, row: total) })
                })
                .padding(.top, 12)
            }
        }
    }

    /// What edits the target. One that is a single loan's plan opens that plan's form, the loan
    /// card's own Edit plan, which the card then leaves to this button (one control, one place).
    private func editTarget(_ category: JSON) -> (label: String, symbol: String, action: () -> Void) {
        if let planned = soleLinkedLoan(category) { return (String(localized: "Edit plan"), Self.planSymbol, { loanFor = LoanEditor.planOf(planned) }) }
        let linked = EffectiveTarget.linked(category: category, summary: total)
        return (linked ? String(localized: "Edit plan") : String(localized: "Edit target"), linked ? Self.planSymbol : "pencil", { route.append(.target) })
    }

    /// "+45.00", kept whole in right-to-left text; the mask alone while amounts are hidden.
    private func plus(_ cents: Int64, _ currency: String) -> String {
        AmountPrivacy.shared.hidden ? AmountPrivacy.mask : AppLanguage.leftToRight("+" + money(cents, currency))
    }

    /// A keypad shortcut's label: what a Quick assign option would set Assigned to.
    private func suggestion(_ mode: String, _ amount: String) -> String {
        switch mode {
        case "assignedLastMonth": return String(localized: "Last month \(amount)")
        case "spentLastMonth": return String(localized: "Spent last month \(amount)")
        case "averageAssigned": return String(localized: "Avg assigned \(amount)")
        default: return String(localized: "Avg spent \(amount)")
        }
    }

    private func chip(_ text: String, _ action: @escaping () -> Void) -> some View {
        Button(amounts: text, action: action)
            .font(.subheadline.weight(.semibold))
            .buttonStyle(.bordered)
            .buttonBorderShape(.capsule)
            .tint(.urAccent)
    }

    private func menu(_ category: JSON, payment: Bool) -> some View {
        Menu {
            if !payment { Button { route.append(.details) } label: { Label("Name, group & note", systemImage: "pencil") } }
            Button { route.append(.history) } label: { Label("Money moves this month", systemImage: "clock.arrow.circlepath") }
            if !payment, ShoppingRuns.supported {
                if ShoppingRuns.running == categoryId {
                    Button { ShoppingRuns.end() } label: { Label("End the shopping run", systemImage: "cart.badge.minus") }
                } else {
                    Button { ShoppingRuns.start(categoryId, store: store) } label: { Label("Start a shopping run", systemImage: "cart") }
                }
            }
            Button {
                // Asked from Budget, about this category.
                asking = AssistantRequest(page: "budget", category: categoryId, text: String(localized: "Help me with \(category.text("name")) this month."))
            } label: {
                Label("Ask the assistant", systemImage: "sparkles")
            }
            let hidden = category.flag("hidden")
            Button {
                let name = category.text("name")
                store.workflow(CategoryActions.save(id: categoryId, hidden: !hidden)) {
                    store.showToast(hidden ? String(localized: "\(name) is shown again.")
                                           : String(localized: "Hid \(name). Find it under Hidden categories."), undo: true)
                }
                leave()
            } label: { Label(hidden ? "Show category" : "Hide category", systemImage: hidden ? "eye" : "eye.slash") }
            if !payment {
                Divider()
                Button(role: .destructive) { route.append(.delete) } label: { Label("Delete category", systemImage: "trash") }
            }
        } label: {
            Image(systemName: "ellipsis.circle")
        }
        .accessibilityLabel("Category actions")
    }
}

func moveRow(_ line: MoveLine, _ currency: String) -> some View {
    ValueRow(title: line.what, value: Money.plus(line.amount, currency: currency),
             subtitle: line.detail ?? Dates.dayAndMonth(line.at), color: line.amount < 0 ? .urNegative : .primary)
}

/// All of a category's moves this month.
private struct MovesView: View {
    @Environment(BudgetStore.self) private var store
    var categoryId: String
    @State private var loaded = Loaded<[MoveLine]>()

    var body: some View {
        AppList {
            if let moves = loaded.value {
                if moves.isEmpty {
                    Text("No money moved for this category this month.").foregroundStyle(Color.secondary)
                } else {
                    Section {
                        ForEach(moves) { moveRow($0, store.currency) }
                    } footer: {
                        Text("Moves add up to what's assigned in \(Dates.monthLabel(store.month)).")
                    }
                }
            } else if let error = loaded.error {
                FormErrorView(message: error)
            }
        }
        .groupedList()
        .pageProgress(loaded)
        .navigationTitle("Money moves")
        .inlineTitle()
        .loadPage("category.allMoves", scope: "\(categoryId)|\(store.month)", version: store.version, into: $loaded) { [categoryId, month = store.month] in
            try await categoryMoves(store, category: categoryId, month: month)
        }
    }
}

private struct NoteEditor: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var categoryId: String
    @State private var original: JSON?
    @State private var note = ""
    @State private var saving = false
    @State private var edits = FormEdits()
    @State private var error: String?

    var body: some View {
        NavigationStack {
            CompactForm {
                TextField("Note", text: $note, axis: .vertical).lineLimit(5...12)
                if let error { FormErrorView(message: error) }
            }
            .lockedWhileSaving(saving)
            .navigationTitle(store.budget?.row("categories", id: categoryId)?.text("name") ?? String(localized: "Note"))
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { CancelButton(edits: edits, saving: saving) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    SaveButton(saving: saving) {
                        attempt($error, saving: $saving) {
                            guard let original else { throw AppError(String(localized: "This category was deleted.")) }
                            try await store.committingWorkflow(CategoryActions.save(id: categoryId, note: note), original: (collection: "categories", record: original))
                            dismiss()
                        }
                    }
                }
            }
            .retainingEditorDraft("categoryNote", values: ["categoryId": .string(categoryId), "note": .string(note)], edits: edits, ready: original != nil)
            .onAppear { if original == nil { original = store.budget?.row("categories", id: categoryId); note = original?.text("note") ?? "" } }
        }
        .asksBeforeDiscarding(edits, saving: saving)
        .sheetDetents([.medium])
    }
}

/// The target kinds the desktop offers, in its words. Imported kinds stay available only to targets that use them.
private let targetBehaviours: [(id: String, label: String, hint: String)] = { () -> [(id: String, label: String, hint: String)] in
    var behaviours: [(id: String, label: String, hint: String)] = []
    behaviours.append(("set", String(localized: "Set aside each period"), String(localized: "Assign the whole amount every period, whatever is left over.")))
    behaviours.append(("refill", String(localized: "Refill up to each period"), String(localized: "Top up to the amount; money carried forward counts.")))
    behaviours.append(("TB", String(localized: "Maintain a category balance"), String(localized: "Keep at least this much available.")))
    behaviours.append(("TBD", String(localized: "Reach a balance by a date"), String(localized: "Save up to the amount by a chosen date.")))
    return behaviours
}()

/// The days a weekly target can fall on, Sunday first, as the budget numbers them.
private let weekdayNames: [LocalizedStringKey] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"]

/// Which version of a category's target a page of its editor edits (Request 59).
enum TargetPage: Hashable {
    /// The version in effect in the month shown, the page a category's target opens on: its own
    /// target (`from` nil), or the change from an earlier month that applies then.
    case shown(from: String?)
    /// A change ahead, by its month.
    case change(String)
    /// A new change from a later month.
    case new
}

/// Creating or changing a target, as the desktop's editor does: the four behaviours, the amount on
/// the keypad, how often it repeats and from when. It edits the version in effect in the month shown; under the fields, the changes ahead and a new one from
/// a later month, each on a page of its own (Request 59).
private struct TargetEditor: View {
    @Environment(BudgetStore.self) private var store
    var categoryId: String
    var close: () -> Void

    /// "From January 2027": the month a target change takes effect (Request 59). Its own key: the
    /// register's "From %@" is a date filter's start, translated for that.
    static func changeFrom(_ month: String) -> String {
        String(localized: "target.change.from", defaultValue: "From \(Dates.monthLabel(month))",
               comment: "The month a target change starts in: the target applies from this month on (\"From January 2027\"). Not a date range's start, a source, or money moved from a month.")
    }

    /// The page as it opened: a save, an undo or a sync that puts another version in effect doesn't
    /// turn it into another one.
    @State private var page: TargetPage
    /// The month of the change this page edits or adds (a new one's, as picked); nil for the
    /// category's own target.
    @State private var from: String?
    /// The version the page opened with: what a change's fields come from while it's still there
    /// to read, and a new one's.
    @State private var opened: TargetChanges.Version?
    /// The engine's read for the version this page edits, for the From asked (`targetFields`): the
    /// fields open with its first answer; the months, the From's refusal and the changes ahead
    /// follow the budget as it changes.
    @State private var read = Loaded<TargetFields>()
    /// The kind the version opened with: an imported Monthly savings builder or debt payment keeps its choice.
    @State private var openedKind = ""
    @State private var confirmingRemoval = false
    @State private var loaded = false
    @State private var behaviour = "set"
    @State private var pad = PadState(nil)
    @State private var keypad = false
    @State private var due = ""
    @State private var cadence = 1
    @State private var interval = 1
    @State private var weekday = 0
    /// A plain monthly target's day of the month; 0 for none, when it's due on the last day.
    @State private var monthDay = 0
    @State private var start = Dates.currentMonth
    @State private var error: String?
    @State private var saving = false
    /// How the Forecast counts the target: "automatic", "everyday" or "setAside" (F11).
    @State private var treatment = "automatic"
    @State private var edits = FormEdits()
    /// The amount the Forecast treatment's effects are worked out for: the keypad's, once it closes.
    @State private var forecastAmount: Int64 = 0
    /// The engine's word on the treatment for the target as it would be saved.
    @State private var forecast = Loaded<JSON>()
    /// What each field is for (the category's sheet draws it), and whether the keypad was up as it started.
    @Environment(GuideFormTour.self) private var tour: GuideFormTour?
    @State private var keypadAfterTour = false

    init(categoryId: String, page: TargetPage, close: @escaping () -> Void) {
        self.categoryId = categoryId
        self.close = close
        _page = State(initialValue: page)
        switch page {
        case .shown(let from): _from = State(initialValue: from)
        case .change(let from): _from = State(initialValue: from)
        case .new: _from = State(initialValue: nil)
        }
    }

    private var category: JSON? { store.budget?.row("categories", id: categoryId) }
    /// The category's row of the month's figures.
    private var row: JSON? { store.summary?.rows("categories").first { $0.text("id") == categoryId } }

    /// The category's own target: no change's month to save to.
    private var base: Bool { page == .shown(from: nil) }
    /// The page the target opens on, the version in effect in the month shown.
    private var shown: Bool { if case .shown = page { return true } else { return false } }

    /// The version this page edits, as it stands: a change still in the list is read from there.
    private func edited(_ category: JSON) -> TargetChanges.Version {
        if base { return TargetChanges.base(category) }
        if page != .new, let from, let change = TargetChanges.list(row: row).first(where: { $0.from == from }) { return change }
        return opened ?? TargetChanges.Version(from: from, target: 0, goal: .null)
    }

    /// Starts the form's tour; by itself, once the sheet or page is up and settled.
    private func startTour(auto: Bool = false) {
        // "Change from a later month…" shows under the fields of a target that can change (Request 59).
        let changes = shown && category.map(TargetChanges.ordinary) == true
        tour?.start(after: .milliseconds(auto ? 700 : 350)) { Guide.targetStops(behaviour: behaviour, cadence: cadence, interval: interval, changes: changes) }
    }

    /// The keypad steps aside while the tour runs, and comes back after it.
    private func touring(_ active: Bool) {
        if active {
            if keypad { keypadAfterTour = true }
            keypad = false
        } else {
            if keypadAfterTour { keypad = true }
            keypadAfterTour = false
        }
    }

    var body: some View {
        let category = category ?? [:]
        let existing = edited(category).goal
        // An imported goal without a kind is a Monthly savings builder, as the engine reads it.
        let existingType = openedKind
        let need = behaviour == "set" || behaviour == "refill"
        let hasTarget = base ? existing.isObject || category.long("target") > 0 : true
        var options = targetBehaviours
        if existingType == "MF" {
            options.append(("MF", String(localized: "Monthly funding"), String(localized: "An imported target: assign this amount each month.")))
        }
        if existingType == "DEBT" {
            options.append(("DEBT", String(localized: "Monthly debt payment"), String(localized: "An imported target for a loan payment.")))
        }
        return ScrollViewReader { scroll in
        CompactForm {
            if page == .new {
                // The month it starts in, first: the rest is what the target becomes then.
                Section {
                    // Only the months a change can start in (Request 65); a due date due once follows it.
                    MonthRow(title: String(localized: "target.change.fromLabel", defaultValue: "From",
                                           comment: "Label of the month a new target change starts in (the target applies from it on). Not a source account or a date range's start."),
                             month: Binding(get: { from ?? "" }, set: { moveStart(to: $0) }),
                             limits: read.value?.fromLimits ?? MonthLimits())
                } footer: {
                    if let refusal = fromRefusal {
                        Text(refusal).foregroundStyle(Color.urWarning)
                    }
                }
            }
            Section {
                Button {
                    keypad = true
                    pad.fresh = true
                } label: {
                    VStack(spacing: 4) {
                        PadAmount(pad: pad, currency: store.currency, color: keypad ? .urAccent : .primary)
                        Text(behaviour == "TB" || behaviour == "TBD" ? "Balance to reach" : "Amount each period").font(.footnote).foregroundStyle(Color.secondary)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 6)
                }
                .guideField("amount")
                .listRowBackground(keypad ? Color.urAccent.opacity(0.12) : Color.cardBackground)
            } header: {
                // A change says which one it is, above its fields; the months before it keep theirs.
                if page != .new, let from { Text(Self.changeFrom(from)) }
            }
            Section("Target") {
                // The rows a choice brings or takes away below come and go in place.
                Picker("Target", selection: $behaviour.animation(.snappy)) {
                    ForEach(options, id: \.id) { option in
                        let index = options.firstIndex { $0.id == option.id } ?? 0
                        VStack(alignment: .leading, spacing: 2) {
                            Text(option.label)
                            Text(option.hint).font(.footnote).foregroundStyle(Color.secondary)
                        }
                        // The first choice and the last together are the kinds' stop on the tour.
                        .guideField(index == 0 || index == options.count - 1 ? "behavior" : nil, part: index, scrollsHere: false)
                        .tag(option.id)
                    }
                }
                .pickerStyle(.inline)
                .labelsHidden()
            }
            Section {
                if need {
                    Picker("Repeats", selection: $cadence.animation(.snappy)) {
                        Text("Once by a date").tag(0)
                        Text("Monthly").tag(1)
                        Text("Weekly").tag(2)
                        Text("Yearly").tag(13)
                        ForEach(3...12, id: \.self) { Text("Every \($0 - 1) months").tag($0) }
                        Text("Every two years").tag(14)
                    }
                    .guideField("repeat", part: 0)
                    if [1, 2, 13].contains(cadence) {
                        Stepper(value: $interval.animation(.snappy), in: 1...100) { intervalLabel }
                            .guideField("repeat", part: 1, scrollsHere: false)
                    }
                    if cadence == 2 {
                        Picker("Day of week", selection: $weekday) {
                            ForEach(Array(weekdayNames.enumerated()), id: \.offset) { Text($0.element).tag($0.offset) }
                        }
                        .guideField("due")
                    } else if cadence != 1 || interval != 1 {
                        DayPicker(title: cadence == 0 ? String(localized: "Needed by") : String(localized: "First due date"), iso: $due,
                                  earliest: earliestDue)
                            .guideField("due")
                    } else {
                        // A monthly one is due on a day of every month, the last unless one is chosen.
                        Picker("Due day", selection: $monthDay.animation(.snappy)) {
                            Text("Last day of the month").tag(0)
                            ForEach(1...31, id: \.self) { Text(verbatim: Dates.ordinal($0)).tag($0) }
                        }
                        .guideField("due")
                        if monthDay > 28 {
                            Text("In shorter months, it’s due on the last day.").font(.footnote).foregroundStyle(Color.secondary)
                        }
                    }
                }
                if behaviour == "TBD" { DayPicker(title: String(localized: "Reach it by"), iso: $due, earliest: earliestDue).guideField("due") }
                // A change starts in its own month. The target's own start stays before its first
                // change: moved past one, that change would be dropped without a word.
                if behaviour != "TB" && base {
                    MonthRow(title: String(localized: "Starts"), month: Binding(get: { start }, set: { moveStart(to: $0) }),
                             limits: read.value?.startLimits ?? MonthLimits())
                }
            }
            if shown && TargetChanges.ordinary(category) { changesSection(category) }
            if base { forecastSection(forecast.value) }
            if let error { FormErrorView(message: error) }
            if hasTarget && page != .new {
                Section {
                    if base {
                        let changes = TargetChanges.list(row: row).count
                        Button("Remove target", role: .destructive) {
                            if changes == 0 { removeTarget(category.text("name")) } else { confirmingRemoval = true }
                        }
                        // The changes from later months go with it: said first when there are any.
                        .confirmationDialog(Text("Remove the target for \(category.text("name"))?"), isPresented: $confirmingRemoval, titleVisibility: .visible) {
                            Button("Remove target", role: .destructive) { removeTarget(category.text("name")) }
                        } message: {
                            Text("Its \(changes) changes ahead are removed too. You can undo this.")
                        }
                    } else if let from {
                        Button("Remove this change", role: .destructive) { removeChange(from, name: category.text("name"), leaving: true) }
                    }
                }
            }
        }
        .scrollsToGuideField(scroll)
        }
        // The fields show once the engine has said what they open with.
        .opacity(loaded ? 1 : 0)
        .overlay {
            if !loaded, let message = read.error { FormErrorView(message: message) }
        }
        .pageProgress(read)
        .lockedWhileSaving(saving)
        .navigationTitle(page == .new ? "Change from a later month" : hasTarget ? "Edit target" : "Create target")
        .inlineTitle()
        .toolbar {
            // The new change's title whole, on two lines if it needs them, a size smaller before it's
            // cut: between Back and Save in an iPad's column it was "Change from a later m…".
            if page == .new {
                ToolbarItem(placement: .principal) {
                    Text("Change from a later month").font(.headline).multilineTextAlignment(.center).lineLimit(2).minimumScaleFactor(0.8)
                        .fixedSize(horizontal: false, vertical: true)
                        .dynamicTypeSize(...DynamicTypeSize.large)
                        .accessibilityAddTraits(.isHeader)
                }
            }
            // The tour is the target's page's: the fields of a change's are the same ones.
            if tour != nil && shown {
                ToolbarItem(placement: .trailingBar) { GuideFormHelpButton { startTour() }.lockedWhileSaving(saving) }
            }
            ToolbarItem(placement: .confirmationAction) { SaveButton(saving: saving, action: save) }
        }
        .safeAreaInset(edge: .bottom) {
            if keypad { AmountKeypad(pad: pad) { keypad = false }.transition(.move(edge: .bottom)) }
        }
        .animation(.snappy(duration: 0.25), value: keypad)
        // Read as the keypad goes, not at each key: a key would work the form out again.
        .onChange(of: keypad) { _, open in if !open, let cents = pad.cents { forecastAmount = cents } }
        // The Forecast's treatment is the category's, set with its own target.
        .loadPage("target.forecastTreatment", scope: ForecastScope(category: categoryId, form: forecastForm?.serialized() ?? "", base: base),
                  version: store.version, into: $forecast) { [categoryId, form = forecastForm, own = base] in
            guard own else { throw CancellationError() }
            var params: JSON = ["categoryId": .string(categoryId), "today": .string(Dates.today)]
            if let form { params["form"] = form }
            return try await store.query("forecastTreatment", params)
        }
        .loadPage("target.fields", scope: fieldsScope, version: store.version, into: $read) { [categoryId, ask = fieldsScope] in
            try await store.targetFields(category: categoryId, from: ask.from, newChange: ask.newChange)
        }
        .onChange(of: read.stamp) { _, _ in open() }
        .onChange(of: tour?.active == true) { _, active in touring(active) }
        // A new change's date, while it's still the one it opened with, follows its From month.
        .onChange(of: from) { old, new in
            guard page == .new, let old, let new, due == "\(old)-28" else { return }
            due = "\(new)-28"
        }
        // The amount is the draft's own to read: read here, every key would work the form out again.
        .retainingEditorDraft("target", values: ["categoryId": .string(categoryId), "from": .string(from ?? ""), "behaviour": .string(behaviour), "due": .string(due), "cadence": .int(Int64(cadence)), "interval": .int(Int64(interval)), "weekday": .int(Int64(weekday)), "monthDay": .int(Int64(monthDay)), "start": .string(start), "treatment": .string(treatment)],
                              amount: "amountExpression", on: pad, enabled: loaded, edits: edits)
        .asksBeforeGoingBack(edits, saving: saving, close: close)
        .onAppear { open() }
    }

    private struct FieldsScope: Hashable {
        var category: String
        var month: String
        var from: String?
        var newChange: Bool
    }

    /// What this page asks the engine: its version's fields for the month shown, and a new
    /// change's for the From picked (none until the engine has said which From it opens on).
    private var fieldsScope: FieldsScope {
        FieldsScope(category: categoryId, month: store.month, from: base ? nil : from, newChange: page == .new)
    }

    /// Why the From picked can't be used (a month not after the one shown, or one with a change
    /// already), once the engine has read that From.
    private var fromRefusal: String? {
        guard page == .new, read.scope == AmountPrivacy.scope(fieldsScope), let refusal = read.value?.fromRefusal else { return nil }
        return refusal.plain(currency: store.currency, dateName: Money.date)
    }

    /// The changes after the month shown, each opening on its own page and removed with a swipe or
    /// a long press, then a new one from a later month. The form's tour says what a change does.
    @ViewBuilder private func changesSection(_ category: JSON) -> some View {
        let currency = store.currency
        let ahead = read.value?.ahead ?? []
        Section {
            ForEach(ahead, id: \.from) { change in
                let month = change.from
                NavigationLink(value: CategoryRoute.targetChange(month)) {
                    ValueRow(title: Self.changeFrom(month), value: money(change.amount, currency),
                             subtitle: TargetFields.say(change.words, currency: currency))
                }
                // As the loan planner's rate changes: a swipe, or a long press.
                .swipeActions(edge: .trailing) {
                    Button(role: .destructive) { removeChange(month, name: category.text("name"), leaving: false) } label: {
                        Label("Remove", systemImage: "trash")
                    }
                }
                .contextMenu {
                    Button(role: .destructive) { removeChange(month, name: category.text("name"), leaving: false) } label: {
                        Label("Remove this change", systemImage: "trash")
                    }
                }
            }
            NavigationLink(value: CategoryRoute.newTargetChange) {
                Label("Change from a later month…", systemImage: "calendar.badge.plus")
            }
            // What a change does is the tour's last stop (the engine's words, guide/content.rs).
            .guideField("changes")
        } header: {
            if !ahead.isEmpty { Text("Changes ahead") }
        }
    }

    private struct ForecastScope: Hashable {
        var category: String
        var form: String
        var base: Bool
    }

    /// The form as it would be saved, for the engine's read of its Forecast treatment (one with no
    /// amount yet, or that can't be saved yet, reads the saved target); nil on a change's page.
    private var forecastForm: JSON? {
        guard base, let category, forecastAmount > 0 else { return nil }
        return form(category, amount: forecastAmount)
    }

    /// How the Forecast counts the target: the choice where the engine offers one, with what
    /// Automatic does and why; a saved choice that can't count now, with a reset; one the target
    /// can't keep, said (desktop TargetEditor.tsx).
    @ViewBuilder private func forecastSection(_ read: JSON?) -> some View {
        let currency = store.currency
        if let read, read.flag("offer") {
            Section {
                // The label above its choice: "Automatic: Everyday spending" beside the label
                // would drop under it, indented (A6-F89).
                VStack(alignment: .leading, spacing: 2) {
                    Text("Forecast treatment")
                    Picker("Forecast treatment", selection: $treatment) {
                        Text("Automatic: \(forecastTreatmentName(read.text("automatic")))").tag("automatic")
                        Text("Everyday spending").tag("everyday")
                        Text("Money set aside").tag("setAside")
                    }
                    .labelsHidden()
                    .pickerStyle(.menu)
                }
            } footer: {
                Text(amounts: forecastTreatmentHelp(read, choice: treatment, currency: currency))
            }
        } else if let read, !read.text("saved").isEmpty, read.flag("stale") || !read.text("suppressed").isEmpty {
            let stale = read.flag("stale")
            Section {
                LabeledContent("Forecast treatment",
                               value: !stale && treatment == "automatic" ? String(localized: "Automatic") : forecastTreatmentName(read.text("saved")))
                if !stale && treatment != "automatic" {
                    Button("Reset to Automatic") { treatment = "automatic" }
                }
            } footer: {
                Text(amounts: stale ? String(localized: "Saving removes the Forecast treatment: the Forecast counts this target on its own dates, or not at all.")
                     : treatment == "automatic" ? String(localized: "Saving resets it to Automatic.")
                     : forecastTreatmentHelp(read, choice: treatment, currency: currency))
            }
        }
    }

    /// "Every 2 weeks": the stepper's label, in the unit the target repeats in.
    private var intervalLabel: Text {
        switch cadence {
        case 2: return Text("Every \(interval) weeks")
        case 13: return Text("Every \(interval) years")
        default: return Text("Every \(interval) months")
        }
    }

    /// The fields' timing as they stand.
    private var timing: TargetTiming {
        TargetTiming(behaviour: behaviour, cadence: cadence, interval: interval, weekday: weekday, monthDay: monthDay, start: start, due: due)
    }

    /// The month the version this page edits starts in: the target's Starts, or the change's From.
    private var startMonth: String { base ? start : from ?? "" }

    /// The first day a target due once can be due: the month it starts in (Request 65).
    private var earliestDue: String? { TargetTiming.earliestDue(startingIn: startMonth, once: timing.once) }

    /// Starts (or a new change's From) picked: a target due once that would then be due before it
    /// starts is due in that month instead, which the save would otherwise refuse (Request 65).
    private func moveStart(to month: String) {
        if base { start = month } else { from = month }
        due = TargetTiming.due(due, startingIn: month, once: timing.once)
    }

    /// Opens the fields on the engine's first answer for this page. A new change first learns
    /// the From it opens on, and opens with that month's answer.
    private func open() {
        guard !loaded, let category, read.current, read.scope == AmountPrivacy.scope(fieldsScope), let fields = read.value else { return }
        if page == .new && from == nil {
            from = fields.defaultFrom
            return
        }
        loaded = true
        let version: TargetChanges.Version
        switch page {
        case .shown(nil):
            version = TargetChanges.base(category)
        case .shown(let from?):
            version = TargetChanges.list(row: row).first { $0.from == from } ?? TargetChanges.inEffect(category, row: row)
        case .change(let from):
            version = TargetChanges.list(row: row).first { $0.from == from } ?? TargetChanges.Version(from: from, target: 0, goal: .null)
        case .new:
            // What the month shown has, from the first month that can change.
            version = TargetChanges.inEffect(category, row: row)
        }
        opened = version
        // The fields and amount as the engine reads the version: a new target starts in
        // the month shown; a new change's date falls in its own month.
        let timing = fields.timing
        let target = fields.amount
        openedKind = timing.behaviour
        pad = PadState(target > 0 ? target : nil)
        keypad = target <= 0
        behaviour = timing.behaviour
        start = timing.start
        due = timing.due
        cadence = timing.cadence
        interval = timing.interval
        weekday = timing.weekday
        monthDay = timing.monthDay
        let saved = category.text("forecastTreatment")
        treatment = ["everyday", "setAside"].contains(saved) ? saved : "automatic"
        forecastAmount = max(0, target)
        if shown && Guide.formTourStartsItself("target", guided: false, practice: GuidePractice.isPractice(store.budget)) {
            startTour(auto: true)
        }
    }

    private func save() {
        attempt($error, saving: $saving) {
            guard let category else { throw AppError(String(localized: "This category was deleted.")) }
            guard loaded else { return }
            guard let amount = pad.cents else { throw AppError(String(localized: "Finish the sum first.")) }
            guard amount > 0 else {
                throw AppError(base ? String(localized: "Enter a target amount, or remove the target.")
                               : page == .new ? String(localized: "Enter a target amount.")
                               : String(localized: "Enter a target amount, or remove this change."))
            }
            let form = self.form(category, amount: amount)
            let name = category.text("name")
            if !base, let from {
                // A month not after the one shown, or one with a change already (saving would replace
                // it), as the engine reads the budget now; it refuses the rest itself.
                if page == .new, let refusal = try await store.targetFields(category: categoryId, from: from, newChange: true).fromRefusal {
                    throw AppError(refusal.plain(currency: store.currency, dateName: Money.date))
                }
                try await store.saveTargetChange(category: categoryId, form: form)
                store.showToast(String(localized: "Set the \(name) target from \(Dates.monthLabel(from)) to \(money(amount, store.currency))."), undo: true)
                close()
                return
            }
            // What the treatment becomes is worked out for the target as saved: a choice it can't
            // keep goes with the old one. Without a choice, saved or made, it's the plain save.
            let saved = category.text("forecastTreatment")
            var change: String?
            if treatment != "automatic" || !saved.isEmpty {
                let read = try await store.query("forecastTreatment", ["categoryId": .string(categoryId), "today": .string(Dates.today), "form": form])
                change = forecastTreatmentToSave(read, choice: treatment)
            }
            try await store.saveTarget(category: categoryId, form: form, treatment: change)
            store.showToast(String(localized: "Set the \(name) target to \(money(amount, store.currency))."), undo: true)
            close()
        }
    }

    /// The whole target, its changes from later months with it.
    private func removeTarget(_ name: String) {
        attempt($error, saving: $saving) {
            try await store.removeTarget(category: categoryId)
            store.showToast(String(localized: "Removed the \(name) target."), undo: true)
            close()
        }
    }

    /// One change: the version before it carries on in its months. From its own page, the page
    /// goes; from the list, the list stays.
    private func removeChange(_ month: String, name: String, leaving: Bool) {
        attempt($error, saving: $saving) {
            try await store.removeTargetChange(category: categoryId, from: month)
            store.showToast(String(localized: "Removed the \(name) target change from \(Dates.monthLabel(month))."), undo: true)
            if leaving { close() }
        }
    }

    /// What the editor sends to save or preview `amount`: its fields, the month shown, the change's
    /// month (none for the category's own target). The engine builds the goal from it (target_changes/form.rs), over the version as stored: timing
    /// left as it opened stays as the goal had it.
    private func form(_ category: JSON, amount: Int64) -> JSON {
        timing.form(amount: amount, month: store.month, from: base ? nil : from, newChange: page == .new)
    }
}

// MARK: Forecast treatment (F11)

/// "Everyday spending" or "Money set aside": a saved or automatic treatment's name.
func forecastTreatmentName(_ treatment: String) -> String {
    treatment == "setAside" ? String(localized: "Money set aside") : String(localized: "Everyday spending")
}

/// What the saved choice becomes when the target is saved with `choice`, from the engine's
/// `forecastTreatment` read of that target; nil for no change (desktop forecastTreatment.ts).
func forecastTreatmentToSave(_ read: JSON?, choice: String) -> String? {
    guard let read, read.isObject else { return nil }
    // A choice the target can't keep goes with the old target.
    if read.flag("stale") { return "automatic" }
    let saved = read.text("saved")
    // A dormant choice can only be reset.
    if !read.flag("offer") { return !saved.isEmpty && choice == "automatic" ? "automatic" : nil }
    return choice == (saved.isEmpty ? "automatic" : saved) ? nil : choice
}

/// Why Automatic counts the target as it does, then what `choice` does now; or why a saved
/// choice doesn't count at the moment.
func forecastTreatmentHelp(_ read: JSON, choice: String, currency: String) -> String {
    let saved = read.text("saved")
    if !saved.isEmpty, !read.text("suppressed").isEmpty {
        let name = forecastTreatmentName(saved)
        switch read.text("suppressed") {
        case "schedule": return String(localized: "Kept as \(name), but not used now: a repeating schedule in this category already counts in the Forecast.")
        case "loan": return String(localized: "Kept as \(name), but not used now: a loan's payoff plan pays from this category and already counts in the Forecast.")
        default: return String(localized: "Kept as \(name), but not used now: the Forecast leaves out hidden categories.")
        }
    }
    let why: String
    switch read.text("automaticReason") {
    case "savingsGroup": why = String(localized: "Automatic counts it as money set aside, because its group is named for saving.")
    case "spendingGroup": why = String(localized: "Automatic counts it as everyday spending, because its group isn't named for saving.")
    default: why = String(localized: "Automatic counts it as everyday spending.")
    }
    switch read.text("supersededBy") {
    case "history":
        return why + " " + String(localized: "Your last three months of spending set the Forecast now, so this choice doesn't change it.")
    case "typed":
        let amount = money(read.long("everyday"), currency)
        return why + " " + String(localized: "You typed everyday spending of \(amount) a month on the Forecast, which it uses instead.")
    default:
        guard let option = read.rows("options").first(where: { $0.text("treatment") == choice }), option.long("delta") != 0 else { return why }
        let amount = money(option.long("suggested"), currency)
        return why + " " + String(localized: "Suggested everyday spending becomes \(amount) a month.")
    }
}



/// A category's name, group, note and whether it's hidden.
private struct CategoryDetailsEditor: View {
    @Environment(BudgetStore.self) private var store
    var categoryId: String
    var close: () -> Void
    @State private var name = ""
    @State private var group = ""
    @State private var note = ""
    @State private var hidden = false
    @State private var original: JSON?
    @State private var loaded = false
    @State private var saving = false
    @State private var error: String?
    @State private var edits = FormEdits()

    var body: some View {
        let groups = store.budget.map(groupNames) ?? []
        CompactForm {
            TextField("Name", text: $name)
            Picker("Group", selection: $group) {
                ForEach(groups.contains(group) ? groups : groups + [group], id: \.self) { Text($0).tag($0) }
            }
            TextField("Note", text: $note, axis: .vertical).lineLimit(3...8)
            Toggle(isOn: $hidden) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Hidden")
                    Text("Hidden categories keep their money and history").font(.footnote).foregroundStyle(Color.secondary)
                }
            }
            if let error { FormErrorView(message: error) }
        }
        .lockedWhileSaving(saving)
        .navigationTitle("Name, group & note")
        .inlineTitle()
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                SaveButton(saving: saving) {
                    attempt($error, saving: $saving) {
                        guard let original else {
                            throw AppError(String(localized: "This category was deleted."))
                        }
                        // One change: the engine trims and checks the name, and a new group puts it last there.
                        try await store.committingWorkflow(CategoryActions.save(id: categoryId, name: name, group: group, hidden: hidden, note: note),
                                                           original: (collection: "categories", record: original))
                        close()
                    }
                }
                .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty || group.isEmpty)
            }
        }
        .retainingEditorDraft("category", values: ["categoryId": .string(categoryId), "name": .string(name), "note": .string(note), "group": .string(group), "hidden": .bool(hidden)], edits: edits, ready: loaded)
        .asksBeforeGoingBack(edits, saving: saving, close: close)
        .onAppear {
            guard !loaded, let category = store.budget?.row("categories", id: categoryId) else { return }
            loaded = true
            original = category
            name = category.text("name")
            group = category.text("group")
            note = category.text("note")
            hidden = category.flag("hidden")
        }
    }
}

/// The month of a category delete's preview that its before-and-after figures show: the engine's
/// `summaryMonth` (this month, or a later one the delete moves). Not the last of `months`: that's
/// the rollover after it, January on 17 December (CategoryReplacement.tsx, CategoryReplacement.kt).
func replacementSummary(_ shown: JSON) -> JSON? {
    let month = shown.text("summaryMonth")
    return month.isEmpty ? nil : shown["months"].array.first { $0.text("month") == month }
}

/// A before-and-after figure of a category delete. Amounts never wrap: beside the label while they
/// leave it room (the label wraps there, as before), else under it (always at accessibility
/// sizes, as the budget rows stack), and before over "→ after" when one line of figures is too wide.
private struct DeleteFigureRow: View {
    var label: String
    var before: Int64
    var after: Int64
    var currency: String
    @Environment(\.dynamicTypeSize) private var typeSize
    /// The least room the label keeps beside the figures (`CategoryLine`'s names keep 108).
    @ScaledMetric(relativeTo: .body) private var labelRoom: CGFloat = 108

    var body: some View {
        ViewThatFits(in: .horizontal) {
            if !typeSize.isAccessibilitySize {
                HStack {
                    Text(label).frame(minWidth: labelRoom, idealWidth: labelRoom, maxWidth: .infinity, alignment: .leading)
                    figures
                }
            }
            VStack(alignment: .leading, spacing: 4) {
                Text(label)
                figures.frame(maxWidth: .infinity, alignment: .trailing)
            }
            VStack(alignment: .leading, spacing: 4) {
                Text(label)
                VStack(alignment: .trailing, spacing: 2) {
                    amount(before).foregroundStyle(Color.secondary)
                    HStack(spacing: 6) {
                        arrow
                        amount(after)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .trailing)
            }
        }
        .monospacedDigit()
        .accessibilityElement(children: .combine)
    }

    private var figures: some View {
        HStack(spacing: 6) {
            amount(before).foregroundStyle(Color.secondary)
            arrow
            amount(after)
        }
        .fixedSize()
    }

    private var arrow: some View {
        Image(systemName: "arrow.forward").font(.caption).foregroundStyle(Color.urTertiary).accessibilityHidden(true)
    }

    /// One unbroken line, shrinking a little before it would have to break.
    private func amount(_ cents: Int64) -> some View {
        AmountText(cents, currency).lineLimit(1).minimumScaleFactor(0.7)
    }
}

/// Delete category's "Move its history into" row. Its label and the destination keep their words
/// whole: side by side while each fits on its line, else the destination under its label (always
/// at accessibility sizes, as the figures below stack), the chevron at the row's end (A6-F5).
private struct DeleteDestinationRow: View {
    var destination: String
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        HStack(spacing: 8) {
            ViewThatFits(in: .horizontal) {
                if !typeSize.isAccessibilitySize {
                    HStack {
                        label
                        Spacer(minLength: 8)
                        value
                    }
                }
                VStack(alignment: .leading, spacing: 2) {
                    label
                    value
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            Image(systemName: "chevron.forward").font(.footnote.weight(.semibold)).foregroundStyle(Color.urTertiary)
        }
    }

    private var label: some View { Text("Move its history into").foregroundStyle(Color.primary) }
    private var value: some View { Text(destination).foregroundStyle(Color.secondary) }
}

/// Deleting a category moves its history into another one, or Unassigned, and can keep it as a
/// subcategory of the one it moves to (brief 03b). The engine's `categoryReplacementPreview` says
/// what uses it, what moves and the month's figures before and after; the delete carries that
/// preview's key, so a budget that changed meanwhile is checked again before anything moves.
private struct DeleteCategoryView: View {
    @Environment(BudgetStore.self) private var store
    var categoryId: String
    var close: () -> Void
    @State private var replacement = Unassigned
    @State private var confirmed = false
    @State private var picking = false
    @State private var saving = false
    @State private var error: String?
    @State private var keep = false
    @State private var childName = ""
    /// One id for the dialog, so a retry after a save that landed isn't a second subcategory.
    @State private var childId = "sc-" + UUID().uuidString.lowercased()
    @State private var loans = ""
    @State private var relink = false
    @State private var shared = false
    /// The engine's preview, and the request it answers.
    @State private var preview: (request: JSON, value: JSON)?
    /// The delete was refused as stale: the figures shown are a fresh reading to confirm again.
    @State private var changed = false
    /// Hidden amounts (AmountPrivacy): the before-and-after figures show with this review's eye.
    @State private var reveal = AmountReveal()

    var body: some View {
        let budget = store.budget ?? [:]
        let name = budget.row("categories", id: categoryId)?.text("name") ?? String(localized: "category")
        let destination = destinationName(budget)
        let asked = request(name)
        let shown = preview?.request == asked ? preview?.value : nil
        let used = shown?.flag("used") ?? false
        CompactForm {
            if let shown {
                if used {
                    Text("It has \(usageText(shown["usage"])).").foregroundStyle(Color.secondary)
                    Button { picking = true } label: { DeleteDestinationRow(destination: destination) }
                    if store.supportsPlans && replacement != Unassigned && shown.flag("keepOffered") { keepSection(shown, name: name, destination: destination) }
                    if replacement != Unassigned && !shown["fundedLoans"].array.isEmpty { loanSection(shown, destination: destination) }
                    if let month = replacementSummary(shown), !shown.has("error") { figures(month, destination: destination) }
                    Section {
                        Toggle("Delete this category and move its history", isOn: $confirmed)
                    } footer: {
                        Text("Transactions, schedules, defaults and loan categories move to the destination. Monthly assignments combine with its assignments; Unassigned takes them back.")
                    }
                } else {
                    Text("It has no transactions or assigned money.").foregroundStyle(Color.secondary)
                }
                if !changed, shown.has("error") { FormErrorView(message: shown.text("error")) }
            } else {
                Section { ProgressRow() }
            }
            if changed { FormErrorView(message: String(localized: "The category or its history changed since you checked. Check the figures again and confirm.")) }
            if let error { FormErrorView(message: error) }
            Section {
                Button(role: .destructive) { delete(asked, shown: shown, name: name, destination: destination) } label: {
                    HStack {
                        Text("Delete \(name)")
                        Spacer()
                        // The spinner's room is kept from the start, for it to show in if the delete takes a moment.
                        SlowSpinner(busy: saving) { Color.clear.frame(width: 20, height: 20) }
                    }
                }
                .disabled(shown == nil || shown?.has("error") == true || (used && !confirmed) || (keep && childName.trimmingCharacters(in: .whitespaces).isEmpty))
                .lockedWhileSaving(saving)
            }
        }
        .navigationTitle("Delete category")
        .inlineTitle()
        .task(id: "\(asked.serialized())|\(store.version)") { await read(asked) }
        // What was confirmed belongs to the request: another destination or choice asks again.
        .onChange(of: asked) { _, _ in confirmed = false; changed = false }
        .onAppear { if childName.isEmpty { childName = name } }
        .sheet(isPresented: $picking) {
            NavigationStack {
                CategoryPicker(title: String(localized: "Move history into"), selected: replacement, includeUnassigned: true,
                               includePayment: false, excluding: categoryId) { id in
                    replacement = id
                    keep = false
                    loans = ""
                    relink = false
                    shared = false
                    picking = false
                }
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { picking = false } } }
            }
        }
    }

    /// The request for the preview and the delete alike.
    private func request(_ name: String) -> JSON {
        var r: JSON = ["id": .string(categoryId), "replacement": .string(replacement)]
        if keep && replacement != Unassigned {
            let same = preview?.value["sameName"].array ?? []
            if let active = same.first(where: { !$0.flag("archived") }) {
                r["keepAsSubcategory"] = ["mode": "reuse", "id": .string(active.text("id"))]
            } else if let archived = same.first(where: { $0.flag("archived") }) {
                r["keepAsSubcategory"] = ["mode": "restore", "id": .string(archived.text("id"))]
            } else {
                let typed = childName.trimmingCharacters(in: .whitespaces)
                r["keepAsSubcategory"] = ["mode": "create", "id": .string(childId), "name": .string(typed.isEmpty ? name : typed)]
            }
        }
        if replacement != Unassigned && !loans.isEmpty { r["loans"] = .string(loans) }
        if relink { r["relinkTarget"] = true }
        if shared { r["confirmSharedLoans"] = true }
        return r
    }

    private func read(_ asked: JSON) async {
        do {
            let value = try await store.query("categoryReplacementPreview", asked)
            if !Task.isCancelled { preview = (asked, value) }
        } catch {
            if !Task.isCancelled { self.error = error.localizedDescription }
        }
    }

    @ViewBuilder private func keepSection(_ shown: JSON, name: String, destination: String) -> some View {
        let same = shown["sameName"].array
        Section {
            Toggle("Keep \(name) as a subcategory of \(destination)", isOn: $keep)
            if keep {
                if let active = same.first(where: { !$0.flag("archived") }) {
                    Text("Uses \(destination)'s subcategory \(active.text("name")).").font(.footnote).foregroundStyle(Color.secondary)
                } else if let archived = same.first(where: { $0.flag("archived") }) {
                    Text("Restores \(destination)'s archived subcategory \(archived.text("name")).").font(.footnote).foregroundStyle(Color.secondary)
                } else {
                    TextField("Subcategory name", text: $childName).wordsCapitalized()
                }
            }
        } footer: {
            if keep, shown.has("counts") {
                let counts = shown["counts"]
                let labeled = Int(counts.long("labeled")), plain = Int(counts.long("keptPlain"))
                Text(plain > 0
                     ? String(localized: "\(labeled) lines get the subcategory; \(plain) can't have one and stay \(destination)'s own.", locale: .app)
                     : String(localized: "\(labeled) lines get the subcategory.", locale: .app))
            }
        }
    }

    @ViewBuilder private func loanSection(_ shown: JSON, destination: String) -> some View {
        let target = shown.text("replacementTarget")
        Section {
            Picker("Loan payoff plan", selection: $loans) {
                Text("Choose").tag("")
                Text("Fund it from \(destination)").tag("move")
                Text("Stop funding it from a category").tag("unlink")
            }
            if loans == "move" && target == "other" {
                Toggle("Replace \(destination)'s own target with the loan's", isOn: $relink)
            }
            if loans == "move" && target == "loan" {
                Toggle("Fund this loan from \(destination) along with the loans it funds already", isOn: $shared)
            }
        }
    }

    @ViewBuilder private func figures(_ month: JSON, destination: String) -> some View {
        let currency = store.currency
        let before = month["before"], after = month["after"]
        Section {
            // The engine's readyToAssign is what the app calls Unassigned everywhere else.
            figureRow(String(localized: "Unassigned"), before.long("readyToAssign"), after.long("readyToAssign"), currency)
            if replacement != Unassigned {
                figureRow(destination, before.long("replacement"), after.long("replacement"), currency)
            }
            figureRow(String(localized: "Overspending"), before.long("overspending"), after.long("overspending"), currency)
            figureRow(String(localized: "Set aside for card payments"), before.long("reserved"), after.long("reserved"), currency)
        } header: {
            HStack {
                // Month and year, as Android's: a month in another year says which.
                Text("Before and after, \(Dates.monthLabel(month.text("month")))")
                Spacer()
                AmountRevealButton(reveal: reveal).textCase(nil)
            }
        }
        .amountsRevealed(reveal.revealed)
    }

    private func figureRow(_ label: String, _ before: Int64, _ after: Int64, _ currency: String) -> some View {
        DeleteFigureRow(label: label, before: before, after: after, currency: currency)
    }

    /// "3 transactions, 1 schedule and its assigned money", from the engine's usage: a sentence's
    /// list in the app's language (it read "2 transactions, its assigned money" with no "and").
    private func usageText(_ usage: JSON) -> String {
        let transactions = Int(usage.long("transactions")), schedules = Int(usage.long("schedules"))
        let payees = Int(usage.long("payees")), rules = Int(usage.long("rules")), loans = Int(usage.long("loans"))
        let deposits = Int(usage.long("termDeposits")), goals = Int(usage.long("savingsGoals"))
        return AppLanguage.list([
            transactions > 0 ? transactionCount(transactions) : nil,
            schedules > 0 ? String(localized: "\(schedules) schedules", locale: .app) : nil,
            payees > 0 ? String(localized: "\(payees) payee defaults", locale: .app) : nil,
            rules > 0 ? String(localized: "\(rules) rules", locale: .app) : nil,
            loans > 0 ? String(localized: "\(loans) loans", locale: .app) : nil,
            deposits > 0 ? String(localized: "\(deposits) certificates", locale: .app) : nil,
            goals > 0 ? String(localized: "\(goals) savings goals", locale: .app) : nil,
            usage.long("assignments") > 0 ? String(localized: "its assigned money") : nil,
        ].compactMap { $0 })
    }

    private func delete(_ asked: JSON, shown: JSON?, name: String, destination: String) {
        guard let shown, !saving else { return }
        let used = shown.flag("used")
        var action = asked
        action["type"] = "deleteCategory"
        if used || keep {
            action["confirmedPreviewKey"] = .string(shown.text("previewKey"))
        } else {
            // Unused, it goes without a replacement, which the engine allows only for a category nothing uses.
            action = ["type": "deleteCategory", "id": .string(categoryId)]
        }
        let kept = keep && replacement != Unassigned
        saving = true
        error = nil
        changed = false
        Task { @MainActor in
            defer { saving = false }
            do {
                try await store.committingWorkflow(action)
                store.showToast(kept ? String(localized: "Deleted \(name). It's a subcategory of \(destination) now.")
                                : used ? String(localized: "Deleted \(name). Its history moved to \(destination).")
                                : String(localized: "Deleted \(name)."), undo: true)
                close()
            } catch {
                if error.serviceCode == EngineCodes.stale {
                    // Nothing moved: read again and ask again, never retried by itself.
                    changed = true
                    confirmed = false
                    await read(asked)
                } else {
                    self.error = error.localizedDescription
                }
            }
        }
    }

    /// Where the history goes: Unassigned, or the chosen category's name.
    private func destinationName(_ budget: JSON) -> String {
        guard replacement != Unassigned, let category = budget.row("categories", id: replacement) else { return String(localized: "Unassigned") }
        return category.text("name")
    }
}

/// A linked loan goal's target in the category sheet (funding.rs EffectiveTarget): the plan's
/// amount and, under it, its parts (paid, minimum, extras), which add up to it; then earlier
/// months' unpaid installments, asked for on top (A6-F74); and what a later month's money holds
/// for an earlier due date. BudgetInspector.tsx on desktop.
private struct LinkedTargetRows: View {
    let target: JSON
    let currency: String

    /// Said when none of its loans' plans could be read (the engine asks for nothing then, so the
    /// plan's 0.00 isn't its amount), or only some (what it asks for may be short).
    private var unread: String { String(localized: "A planned loan couldn't be projected, so its payments are missing here.") }

    var body: some View {
        if target.text("review") == "membership" {
            NavigationLink(value: CategoryRoute.target) {
                ValueRow(title: String(localized: "Loan plan"), value: "",
                         subtitle: String(localized: "The loans funded from this category don't match its target. Open the planner to review them."))
            }
        } else if target.text("review") == "unavailable" {
            NavigationLink(value: CategoryRoute.target) {
                ValueRow(title: String(localized: "Loan plan"), value: "", subtitle: unread)
            }
        } else {
            NavigationLink(value: CategoryRoute.target) {
                ValueRow(title: String(localized: "Loan plan"), value: money(target.long("amount"), currency), subtitle: held)
            }
            ForEach(EffectiveTarget.planParts(target), id: \.key) { part in
                ValueRow(title: title(part.key), value: money(part.amount, currency))
            }
            let earlier = EffectiveTarget.earlier(target)
            if earlier > 0 {
                ValueRow(title: String(localized: "Unpaid from earlier months"), value: money(earlier, currency),
                         subtitle: String(localized: "On top of this month's plan"), color: .urWarning)
            }
            if target.flag("overdue") && target.long("unmetRequired") > 0 {
                Text("A minimum payment is past due.").font(.footnote).foregroundStyle(Color.urWarning)
            }
            if target.flag("incomplete") {
                Text(unread).font(.footnote).foregroundStyle(Color.urWarning)
            }
        }
    }

    private func title(_ part: String) -> String {
        switch part {
        case "paid": return String(localized: "Paid this month")
        case "required": return String(localized: "Minimum payment")
        case "scheduledExtra": return String(localized: "Scheduled extra")
        default: return target.flag("snoozed") ? String(localized: "Extra payment (snoozed)") : String(localized: "Extra payment")
        }
    }

    /// "450.00 held for Jan 20 · 50.00 free" for a later month whose money waits for an earlier due date.
    private var held: String? {
        let amount = target.long("heldForEarlier")
        let until = target.text("heldUntil")
        guard amount > 0, !until.isEmpty else { return nil }
        return String(localized: "\(money(amount, currency)) held for \(Money.date(until)) · \(money(max(0, target.long("free")), currency)) free")
    }
}

/// A linked loan goal's "target" page: its target is the plan, edited in the payoff planner.
private struct LinkedTargetPage: View {
    @Environment(BudgetStore.self) private var store
    let category: JSON
    let plan: (String) -> Void

    var body: some View {
        let loans = EffectiveTarget.loanIds(category).compactMap { id in store.budget?.row("accounts", id: id).map { (id: id, name: $0.text("name")) } }
        AppList {
            Section {
                Text("This category's target comes from its loan payment plan. Change the plan to change what it asks for.")
                    .foregroundStyle(.secondary)
                ForEach(loans, id: \.id) { loan in
                    Button(loans.count > 1 ? String(localized: "Open planner for \(loan.name)") : String(localized: "Open planner")) {
                        plan(loan.id)
                    }
                    .fontWeight(.semibold)
                }
            }
        }
        .navigationTitle("Edit plan")
        .navigationBarTitleDisplayMode(.inline)
    }
}

/// This month's Spending by subcategory in a category's sheet (Request 35, plan section 4.2), from the
/// engine's breakdown for the budget month across every account, with no report's exclusions.
/// Activity above stays as the budget counts it; Spending is narrower, and what it leaves out is said.
/// A row opens the register on that child's lines (the category's own for No subcategory) for the
/// month, Spending on all of them: the register keeps the choice. Nothing per child but its spending.
private struct ActivitySpendingSection: View {
    @Environment(BudgetStore.self) private var store
    var categoryId: String
    var month: String
    var open: (SubcategoryChoice) -> Void
    @State private var spending = Loaded<ActivitySpending>()
    @State private var attempt = 0
    /// The least room a name keeps beside its figure (`CategoryLine`'s names keep 108).
    @ScaledMetric(relativeTo: .body) private var nameRoom: CGFloat = 108

    var body: some View {
        let currency = store.currency
        Section {
            if let failed = spending.error, spending.value == nil {
                FormErrorView(message: failed)
                Button("Try again") { attempt += 1 }
            } else if let shown = spending.value {
                row(String(localized: "Spending"), shown.total, currency, bold: true) { open(.all) }
                ForEach(shown.rows) { child in
                    row(child.name, child.amount, currency, about: child.archived ? String(localized: "Archived") : nil) { open(child.choice) }
                }
            } else if spending.slow {
                ProgressRow(text: nil)
            }
        } header: {
            Text("Spending by Subcategory")
        } footer: {
            if let shown = spending.value, spending.current, shown.excluded != 0 {
                Text(amounts: String(localized: "Activity also counts \(money(shown.excluded, currency)) moved to or from investments, which Spending leaves out."))
            }
        }
        .heldStill(spending.held)
        .loadPage("category.spending", scope: "\(categoryId)|\(month)", version: store.version, attempt: attempt, into: $spending) {
            let read = ReportMath.activitySpending(try await store.query("subcategoryActivity", ["month": .string(month)]))
            return read[categoryId] ?? ActivitySpending(total: 0, rows: [], excluded: 0, own: 0)
        }
    }

    private func row(_ name: String, _ amount: Int64, _ currency: String, about: String? = nil, bold: Bool = false, action: @escaping () -> Void) -> some View {
        let names = VStack(alignment: .leading, spacing: 2) {
            Text(name).fontWeight(bold ? .semibold : .regular).lineLimit(2)
            if let about { Text(about).font(.footnote).foregroundStyle(Color.secondary) }
        }
        let figure = Text(amounts: money(amount, currency)).fontWeight(bold ? .semibold : .regular).monospacedDigit().lineLimit(1)
        let chevron = Image(systemName: "chevron.forward").font(.footnote.weight(.semibold)).foregroundStyle(Color.urTertiary)
        return Button(action: action) {
            // The name keeps a word's room beside the figure; with less (large text in the
            // inspector) the figure goes under it, rather than "Spend- / ing".
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 10) {
                    names.frame(minWidth: nameRoom, idealWidth: nameRoom, maxWidth: .infinity, alignment: .leading)
                    figure.fixedSize()
                    chevron
                }
                HStack(spacing: 10) {
                    VStack(alignment: .leading, spacing: 4) {
                        names
                        figure.frame(maxWidth: .infinity, alignment: .trailing)
                    }
                    chevron
                }
            }
            .foregroundStyle(Color.primary)
            .contentShape(Rectangle())
        }
        .accessibilityElement(children: .combine)
    }
}
