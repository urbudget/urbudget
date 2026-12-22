import SwiftUI

/// The setup walkthrough: five short screens, each one question and one filled button, that end
/// with a funded budget (`SetupFlow`). A column down the middle of a wide window; half open like a
/// book, the question and its button are on one side of the fold and the answers on the other.
struct SetupWalkthrough: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.fold) private var fold
    @Environment(BudgetStore.self) private var store
    @State private var flow: SetupFlow
    @State private var span = WindowSpan()
    /// The question's width in its column, which the button under it takes too: a list's own
    /// margins aren't the same on every device.
    @State private var column: CGFloat?

    init(request: SetupSession.Request, store: BudgetStore) {
        _flow = State(initialValue: SetupFlow(request, store: store))
    }

    var body: some View {
        let hinge = WideLayout.hinge(across: span, fold: fold)
        ListDetail(split: hinge.map { WideLayout.Split(list: $0.before, gap: $0.width, hinge: true) }) {
            NavigationStack {
                Group {
                    if hinge != nil {
                        ScrollView { SetupQuestion(flow: flow).padding(20) }.frame(maxWidth: .infinity)
                    } else {
                        answers(question: true)
                    }
                }
                .safeAreaInset(edge: .bottom, spacing: 0) { SetupFooter(flow: flow, column: hinge == nil ? column : nil) }
                .background(Color.groupedBackground.ignoresSafeArea())
                .inlineTitle()
                .toolbar { bar }
            }
        } detail: {
            answers(question: false)
        }
        .measuringSpan($span)
        .background(Color.groupedBackground.ignoresSafeArea())
        .animation(.snappy(duration: 0.28), value: flow.step)
        .task { await flow.start() }
        // Sync, or a change made elsewhere: the open budget as it is now.
        .onChange(of: store.version) { _, _ in if !flow.busy { Task { await flow.read() } } }
        .onChange(of: store.budgetKey) { _, _ in if !flow.busy { Task { await flow.read() } } }
        .task(id: "\(flow.step)|\(store.version)|\(flow.drafting)") { await flow.loadPlan() }
        .onChange(of: flow.closed) { _, closed in if closed { dismiss() } }
        .overlay { ToastStack() }
    }

    private func answers(question: Bool) -> some View {
        ScrollViewReader { proxy in
            CompactForm {
                if question {
                    Section {
                        SetupQuestion(flow: flow)
                            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { column = $0 }
                            .listRowBackground(Color.clear)
                            // Below the row's rounded corners, which would cut the ends of the bar.
                            .listRowInsets(EdgeInsets(top: 14, leading: 4, bottom: 4, trailing: 4))
                    }
                }
                switch flow.step {
                case 1: SetupAccountsStep(flow: flow)
                case 2: SetupCategoriesStep(flow: flow)
                case 3: SetupAmountsStep(flow: flow, scroll: { id in
                    // Once iOS has brought the field in at the edge, to the middle of what the keyboard leaves.
                    Task {
                        try? await Task.sleep(for: .milliseconds(120))
                        withAnimation { proxy.scrollTo(id, anchor: .center) }
                    }
                })
                case 4: SetupPlanStep(flow: flow)
                default: SetupKeepStep(flow: flow)
                }
            }
            // Across the fold from the question there's no bar over the answers.
            .contentMargins(.top, question ? nil : 16, for: .scrollContent)
            .scrollDismissesKeyboard(.interactively)
            .lockedWhileSaving(flow.busy)
            .readableWidth(600)
        }
        // Each step opens at its top.
        .id(flow.step)
        .transition(.asymmetric(insertion: .move(edge: flow.forward ? .trailing : .leading), removal: .opacity))
    }

    @ToolbarContentBuilder private var bar: some ToolbarContent {
        ToolbarItem(placement: .leadingBar) {
            if flow.canGoBack {
                Button { flow.back() } label: { Image(systemName: "chevron.backward") }
                    .accessibilityLabel(Text("Back"))
                    .disabled(flow.busy)
            }
        }
        ToolbarItem(placement: .trailingBar) {
            // On the last step the budget is made and there is nothing to skip.
            if flow.step < SetupFlow.steps {
                Button("Skip setup") { flow.skip() }.disabled(flow.busy)
            }
        }
    }
}

/// How far along, and the step's question.
private struct SetupQuestion: View {
    var flow: SetupFlow
    private var step: Int { flow.step }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 5) {
                ForEach(1...SetupFlow.steps, id: \.self) { at in
                    Capsule().fill(at <= step ? Color.urAccent : Color(.tertiarySystemFill)).frame(height: 5)
                }
            }
            .accessibilityHidden(true)
            Text("Step \(step) of \(SetupFlow.steps)").font(.footnote.weight(.semibold)).foregroundStyle(Color.secondary)
            Text(title).font(.title2.bold()).fixedSize(horizontal: false, vertical: true)
                .accessibilityAddTraits(.isHeader)
            if let lead { Text(lead).font(.subheadline).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var title: String {
        switch step {
        case 1: return String(localized: "Where is your money?")
        case 2: return String(localized: "What do you spend on?")
        case 3: return String(localized: "What does a month cost?")
        case 4: return String(localized: "Give your money its jobs")
        default: return String(localized: "How will you keep it up to date?")
        }
    }

    private var lead: String? {
        switch step {
        case 1: return String(localized: "Add each account you spend from, with today's balance. Credit cards too.")
        case 2:
            // Said once its categories are read: a template's to pick from, or the budget's own.
            guard flow.ready else { return nil }
            guard let existing = flow.existing else { return String(localized: "Tap a category to leave it out. You can change all of this later.") }
            return existing.contains { $0.categories.contains(where: \.unused) }
                ? String(localized: "These are your categories. Tap one to leave it out, and add any that are missing.")
                : String(localized: "These are your categories. Add any that are missing.")
        case 3: return String(localized: "Exact for bills, a guess for the rest. Leave it blank where you're not sure.")
        case 4: return String(localized: "Each category gets what its month costs, from the money you have.")
        default: return String(localized: "Pick the one you'll keep doing. You can change it any time.")
        }
    }
}

/// The step's one filled button, with what's wrong and the running total over it, in view however
/// long the step is.
private struct SetupFooter: View {
    var flow: SetupFlow
    var column: CGFloat?
    /// While the keyboard is up the total and the button share a row, for more of the page above it.
    @State private var typing = false
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let row = typing && !typeSize.isAccessibilitySize
        // At the largest sizes there's no such row, and the field being typed in needs the room.
        let note = typing && typeSize.isAccessibilitySize ? nil : flow.note
        let layout = row ? AnyLayout(HStackLayout(spacing: 14)) : AnyLayout(VStackLayout(alignment: .leading, spacing: 10))
        VStack(alignment: .leading, spacing: 10) {
            FormErrorView(message: flow.error)
            layout {
                if let note {
                    Text(amounts: note.styled).font(row ? .footnote : .subheadline).monospacedDigit()
                        .foregroundStyle(flow.noteWarns ? Color.urWarning : Color.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: row ? .infinity : nil, alignment: .leading)
                }
                Button { flow.next() } label: {
                    SlowSpinner(busy: flow.busy, tint: .white) { Text(flow.action).fontWeight(.semibold) }
                        .frame(maxWidth: row && note != nil ? nil : .infinity, minHeight: row ? 26 : 34)
                }
                .buttonStyle(.borderedProminent)
                .buttonBorderShape(.capsule)
                .disabled(!flow.ready)
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillShowNotification)) { note in
            // A hardware keyboard's bar takes no room to speak of.
            let frame = (note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect) ?? .zero
            typing = frame.height > 160
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)) { _ in typing = false }
        .frame(maxWidth: column ?? 592, alignment: .leading)
        .padding(.horizontal, 20)
        .padding(.top, row ? 8 : 12)
        .padding(.bottom, 8)
        .frame(maxWidth: .infinity)
        .background(Color.groupedBackground.ignoresSafeArea())
        .overlay(alignment: .top) { Hairline() }
    }
}

// MARK: Step 1: accounts

private struct SetupAccountsStep: View {
    @Bindable var flow: SetupFlow
    @FocusState private var naming: UUID?

    var body: some View {
        if let accounts = flow.page?.accounts, !accounts.isEmpty {
            Section {
                ForEach(accounts) { account in
                    LabeledContent {
                        AmountText(account.balance, flow.format.currency).monospacedDigit()
                    } label: {
                        Text(verbatim: account.name)
                        Text(verbatim: AccountTypes.label(account.type))
                    }
                }
            }
        }
        ForEach(flow.answers.accounts) { account in
            Section { fields(account) }
        }
        Section {
            Button {
                let account = SetupAccount()
                flow.answers.accounts.append(account)
                // The new account's name, once its row is there.
                Task { naming = account.id }
            } label: { Label("Add another", systemImage: "plus") }
        }
    }

    @ViewBuilder private func fields(_ account: SetupAccount) -> some View {
        let id = account.id
        HStack(spacing: 8) {
            TextField("Name", text: text(id, \.name) { $0.name = $1 }, prompt: Text("e.g. Main account"))
                .accessibilityLabel(Text("Name"))
                .wordsCapitalized()
                .focused($naming, equals: id)
            if removable(account) {
                Button { remove(id) } label: {
                    Image(systemName: "xmark.circle.fill").foregroundStyle(Color.urTertiary).frame(width: 32, height: 32).contentShape(Rectangle())
                }
                .buttonStyle(.borderless)
                .accessibilityLabel(Text("Remove this account"))
            }
        }
        Picker("Type", selection: Binding(get: { row(id).type }, set: { type in change(id) { $0.type = type } })) {
            ForEach(SetupAccount.types, id: \.self) { Text(AccountTypes.label($0)).tag($0) }
        }
        AmountField(title: account.card ? (account.positive ? String(localized: "Positive balance") : String(localized: "What you owe")) : String(localized: "Today's balance"),
                    text: text(id, \.balance) { $0.type(balance: $1) }, prompt: flow.format.editable(0))
        if account.card {
            Picker("Today's balance", selection: Binding(get: { row(id).positive }, set: { positive in change(id) { $0.positive = positive } })) {
                Text("Money owed").tag(false)
                Text("Positive balance").tag(true)
            }
            .pickerStyle(.segmented)
            .labelsHidden()
        }
    }

    // Each field finds its account by id: a field still letting go of the keyboard as its account
    // is taken away finds none, where a place in the list would be another's.
    private func row(_ id: UUID) -> SetupAccount { flow.answers.accounts.first { $0.id == id } ?? SetupAccount() }
    private func change(_ id: UUID, _ edit: (inout SetupAccount) -> Void) {
        guard let index = flow.answers.accounts.firstIndex(where: { $0.id == id }) else { return }
        edit(&flow.answers.accounts[index])
    }
    private func text(_ id: UUID, _ value: KeyPath<SetupAccount, String>, _ set: @escaping (inout SetupAccount, String) -> Void) -> Binding<String> {
        Binding(get: { row(id)[keyPath: value] }, set: { text in change(id) { set(&$0, text) } })
    }

    /// The only row there is stays, and is cleared.
    private var alone: Bool { flow.answers.accounts.count == 1 && flow.page?.accounts.isEmpty != false }
    private func removable(_ account: SetupAccount) -> Bool { !alone || !account.name.isEmpty || !account.balance.isEmpty }
    private func remove(_ id: UUID) {
        withAnimation(.snappy) {
            if alone { flow.answers.accounts = [SetupAccount()] } else { flow.answers.accounts.removeAll { $0.id == id } }
        }
    }
}

// MARK: Step 2: categories

private struct SetupCategoriesStep: View {
    @Bindable var flow: SetupFlow
    @State private var adding = false
    @State private var name = ""
    @FocusState private var typing: Bool

    var body: some View {
        if let existing = flow.existing {
            ForEach(existing) { group in
                chips(group.name) {
                    ForEach(group.categories) { category in
                        SetupChip(name: category.name, on: !flow.removed.contains(category.id), action: category.unused ? { toggle(category.id, in: \.removed) } : nil)
                    }
                }
            }
        } else if flow.ready {
            Section {
                // The set alone: its chips say what it holds. "No categories" isn't offered: Skip setup does that.
                Picker("Categories", selection: Binding(get: { flow.answers.template }, set: { flow.answers.choose(template: $0) })) {
                    ForEach(flow.templates.filter(\.hasCategories)) { Text(verbatim: $0.name).tag($0.id) }
                }
            }
            let places = flow.template?.places ?? []
            ForEach(Self.groups(places), id: \.self) { group in
                chips(group) {
                    ForEach(places.filter { $0.group == group }) { category in
                        SetupChip(name: category.name, on: !flow.answers.leftOut.contains(category.id)) { toggle(category.id, in: \.answers.leftOut) }
                    }
                }
            }
        }
        let own = flow.answers.ownCategories()
        if !own.isEmpty {
            chips(String(localized: "Other")) {
                ForEach(own) { category in
                    SetupChip(name: category.name, on: true, removes: true) {
                        // Blanked, not dropped, so the others keep the place their amounts are kept under.
                        if let place = Int(category.id.dropFirst()) { flow.answers.added[place] = "" }
                    }
                }
            }
        }
        Section {
            if adding {
                HStack {
                    TextField("Category name", text: $name).wordsCapitalized().focused($typing).submitLabel(.done)
                        .onSubmit(add)
                    Button("Add", action: add).buttonStyle(.borderless).disabled(name.trimmingCharacters(in: .whitespaces).isEmpty)
                }
            } else {
                Button {
                    adding = true
                    Task { typing = true }
                } label: { Label("Add your own", systemImage: "plus") }
            }
        }
    }

    private func chips<Chips: View>(_ group: String, @ViewBuilder _ content: () -> Chips) -> some View {
        Section {
            ReportFlowLayout(spacing: 8, lineSpacing: 8) { content() }.padding(.vertical, 4)
        } header: { Text(verbatim: group) }
    }

    static func groups(_ categories: [SetupCategory]) -> [String] {
        categories.reduce(into: []) { if !$0.contains($1.group) { $0.append($1.group) } }
    }

    private func toggle(_ id: String, in set: ReferenceWritableKeyPath<SetupFlow, Set<String>>) {
        if flow[keyPath: set].remove(id) == nil { flow[keyPath: set].insert(id) }
    }

    /// Adds the name and keeps the field, for the next one; Return on an empty field puts it away.
    private func add() {
        let typed = name.trimmingCharacters(in: .whitespaces)
        guard !typed.isEmpty else { adding = false; return }
        withAnimation(.snappy) { flow.answers.added.append(typed) }
        name = ""
        Task { typing = true }
    }
}

/// A category to keep, leave out, or (one of your own) take away; one already in use only shows.
private struct SetupChip: View {
    var name: String
    var on: Bool
    var removes = false
    var action: (() -> Void)?

    init(name: String, on: Bool, removes: Bool = false, action: (() -> Void)?) {
        self.name = name
        self.on = on
        self.removes = removes
        self.action = action
    }

    var body: some View {
        if let action {
            Button(action: action) { label }
                .buttonStyle(.plain)
                .accessibilityLabel(removes ? Text("Remove \(name)") : Text(verbatim: name))
                .accessibilityAddTraits(on && !removes ? .isSelected : [])
        } else {
            label
        }
    }

    private var label: some View {
        HStack(spacing: 6) {
            if on, action != nil, !removes { Image(systemName: "checkmark").font(.caption2.weight(.heavy)).foregroundStyle(Color.urAccent) }
            Text(verbatim: name).font(.subheadline).foregroundStyle(on ? Color.primary : Color.secondary).multilineTextAlignment(.leading)
            if removes { Image(systemName: "xmark").font(.caption2.weight(.heavy)).foregroundStyle(Color.secondary) }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 7)
        .frame(minHeight: 36)
        .background(on ? (action == nil ? Color(.tertiarySystemFill) : Color.urAccent.opacity(0.12)) : .clear, in: Capsule())
        .overlay { if !on { Capsule().strokeBorder(Color.rowSeparator, style: StrokeStyle(lineWidth: 1, dash: [4, 3])) } }
        .contentShape(Capsule())
    }
}

// MARK: Step 3: what a month costs

private struct SetupAmountsStep: View {
    @Bindable var flow: SetupFlow
    /// Brings the field Return goes to into view.
    var scroll: (String) -> Void
    @FocusState private var typing: String?
    @State private var income = false
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let listed = flow.costed
        ForEach(SetupCategoriesStep.groups(listed), id: \.self) { group in
            Section {
                ForEach(listed.filter { $0.group == group }) { category in
                    row(category, next: listed.firstIndex(of: category).flatMap { listed.indices.contains($0 + 1) ? listed[$0 + 1].id : nil })
                        .id(category.id)
                }
            } header: { Text(verbatim: group) }
        }
        Section {
            DisclosureGroup("What comes in each month?", isExpanded: $income) {
                AmountField(title: String(localized: "Income you expect in a month"), text: $flow.answers.income, prompt: flow.format.editable(0))
                Text("Optional. It lets the budget say whether the month fits what you earn.").font(.footnote).foregroundStyle(Color.secondary)
            }
        }
        .onChange(of: flow.answers.income.isEmpty, initial: true) { _, empty in if !empty { income = true } }
    }

    private func row(_ category: SetupCategory, next: String?) -> some View {
        let amount = flow.answers.amounts[category.id] ?? SetupAmount()
        let monthly = amount.monthly(flow.format)
        let stacked = typeSize.isAccessibilitySize
        let layout = stacked ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8)) : AnyLayout(HStackLayout(spacing: 10))
        return layout {
            VStack(alignment: .leading, spacing: 2) {
                Text(verbatim: category.name).fixedSize(horizontal: false, vertical: true)
                if amount.yearly, monthly > 0 {
                    Text(amounts: String(localized: "\(flow.money(monthly)) a month")).font(.footnote).foregroundStyle(Color.secondary)
                }
            }
            .accessibilityHidden(!amount.yearly)
            if !stacked { Spacer(minLength: 0) }
            HStack(spacing: 10) {
                TextField(category.name, text: Binding(get: { flow.answers.amounts[category.id]?.text ?? "" },
                                                       set: { flow.answers.amounts[category.id, default: SetupAmount()].text = $0 }),
                          prompt: AmountField.hint(flow.format.editable(0)))
                    .accessibilityLabel(Text(verbatim: category.name))
                    .decimalKeyboard().monospacedDigit().multilineTextAlignment(AmountField.endAlignment)
                    .privateAmount(amount.text, title: category.name, alignment: AmountField.edge(AmountField.endAlignment))
                    .amountHint(flow.format.editable(0), over: amount.text)
                    .amountDirection()
                    .focused($typing, equals: category.id)
                    .submitLabel(next == nil ? .done : .next)
                    .onSubmit {
                        typing = next
                        if let next { scroll(next) }
                    }
                    .frame(minWidth: 76, maxWidth: stacked ? .infinity : 110)
                period(category, amount.yearly)
            }
        }
    }

    /// A month's amount or a year's, as wide for either so the amounts line up.
    private func period(_ category: SetupCategory, _ yearly: Bool) -> some View {
        Button { flow.answers.amounts[category.id, default: SetupAmount()].yearly.toggle() } label: {
            ZStack {
                Text("a month").opacity(yearly ? 0 : 1)
                Text("a year").opacity(yearly ? 1 : 0)
            }
            .font(.footnote.weight(.semibold))
            .foregroundStyle(yearly ? Color.urAccent : Color.secondary)
            .padding(.horizontal, 10)
            .frame(minHeight: 32)
            .background(yearly ? Color.urAccent.opacity(0.12) : Color(.tertiarySystemFill), in: Capsule())
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .fixedSize()
        .accessibilityLabel(Text("A year's amount, for \(category.name)"))
        .accessibilityAddTraits(yearly ? [.isToggle, .isSelected] : .isToggle)
    }
}

// MARK: Step 4: giving the money its jobs

private struct SetupPlanStep: View {
    @Bindable var flow: SetupFlow
    @State private var open: Set<String> = []
    @State private var slow = false

    var body: some View {
        if let plan = flow.plan {
            let sparing = plan.spared(flow.toSpare) > 0
            // What it comes to is read first, with the leftover's choice in the same box; the table under it is the detail.
            Section {
                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(amounts: plan.month(flow.toSpare, flow.money).styled).fixedSize(horizontal: false, vertical: true)
                        if let cards = plan.cards(flow.money) { Text(amounts: cards.styled).fixedSize(horizontal: false, vertical: true) }
                    }
                    if let spare = plan.spare {
                        Button(sparing ? String(localized: "Keep it for next month") : String(localized: "Put it in \(spare)")) {
                            withAnimation(.snappy) { flow.toSpare.toggle() }
                        }
                        // On the card's own white, so the result's tint doesn't show through it.
                        .buttonStyle(.bordered)
                        .buttonBorderShape(.capsule)
                        .background(Color.cardBackground, in: Capsule())
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.vertical, 4)
                .listRowBackground(tint(plan.tone(flow.toSpare)))
            }
            if !plan.groups.isEmpty || sparing {
                Section {
                    ForEach(plan.groups) { group in
                        DisclosureGroup(isExpanded: Binding(get: { open.contains(group.name) }, set: { if $0 { open.insert(group.name) } else { open.remove(group.name) } })) {
                            ForEach(group.categories) { line(Text(verbatim: $0.name).foregroundStyle(Color.secondary), $0.amount) }
                        } label: {
                            line(Text(verbatim: group.name), group.amount)
                        }
                    }
                    if sparing, let spare = plan.spare { line(Text(verbatim: spare), plan.left, plus: true) }
                }
            }
            Section {
                line(Text("You have").fontWeight(.semibold), plan.have, bold: true)
                line(Text("Left after this").fontWeight(.semibold), sparing ? 0 : plan.left, bold: true)
            }
        } else if flow.error == nil {
            Section {
                ProgressRow("Working it out…").opacity(slow ? 1 : 0).listRowBackground(Color.clear)
            }
            .whenSlow(true, $slow)
        }
    }

    private func line(_ name: Text, _ cents: Int64, plus: Bool = false, bold: Bool = false) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            name.fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            Text(amounts: plus && !AmountPrivacy.shared.hidden ? AppLanguage.leftToRight("+" + flow.money(cents)) : flow.money(cents))
                .monospacedDigit().fontWeight(bold ? .semibold : .regular).foregroundStyle(Color.primary)
        }
    }

    private func tint(_ tone: SetupPlan.Tone) -> Color {
        switch tone {
        case .good: return Color.urPositive.opacity(0.12)
        case .warning: return Color.urWarning.opacity(0.14)
        case .plain: return Color.cardBackground
        }
    }
}

// MARK: Step 5: keeping it up to date

private struct SetupKeepStep: View {
    @Bindable var flow: SetupFlow

    var body: some View {
        Section {
            ForEach(SetupRoute.allCases) { route in
                let chosen = flow.keep == route
                Button { withAnimation(.snappy) { flow.keep = route } } label: {
                    HStack(alignment: .firstTextBaseline, spacing: 12) {
                        Image(systemName: chosen ? "largecircle.fill.circle" : "circle").foregroundStyle(chosen ? Color.urAccent : Color.urTertiary)
                            .accessibilityHidden(true)
                        VStack(alignment: .leading, spacing: 3) {
                            Text(route.title).fontWeight(.medium).foregroundStyle(Color.primary)
                            Text(route.help).font(.footnote).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
                        }
                        Spacer(minLength: 0)
                    }
                    .padding(.vertical, 4)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(chosen ? .isSelected : [])
            }
        }
        if flow.keep == .type {
            Section {
                Toggle("Weekly check-in reminder", isOn: $flow.reminder)
            } footer: {
                Text(verbatim: GuideReminder.when())
            }
        }
    }
}

extension SetupRoute {
    var title: String {
        switch self {
        case .type: return String(localized: "Type it in as I spend")
        case .file: return String(localized: "Import my bank's file")
        case .bank: return String(localized: "Connect my bank")
        }
    }
    var help: String {
        switch self {
        case .type: return String(localized: "Add each purchase when it happens, or catch up once a week.")
        case .file: return String(localized: "About once a week, from your bank's website. Start with tomorrow's transactions.")
        case .bank: return String(localized: "US and Canada, through SimpleFIN, a service you pay for.")
        }
    }
    /// Once it's set up: what to do next, and the button that starts it.
    var ready: (text: String, button: String) {
        switch self {
        case .type: return (String(localized: "Add each purchase as you spend."), String(localized: "Add a transaction"))
        case .file: return (String(localized: "Import your bank's file about once a week."), String(localized: "Import a bank file"))
        case .bank: return (String(localized: "Connect your bank when you're ready."), String(localized: "Connect a bank"))
        }
    }
}

// MARK: The card on Budget

/// On Budget, for a budget that isn't set up yet, whatever made it. Left unfinished: how many steps
/// are left, and the way back in at the first of them, hidden for good with its close. Just
/// finished: a line that says so, with the first thing to do for the way chosen on the last step;
/// closed or used, it never comes back.
struct SetupCard: View {
    var card: SetupStatus.Card
    /// The budget has no accounts: one can be added without the walkthrough.
    var noAccounts: Bool
    var proceed: (Int) -> Void
    var addAccount: () -> Void
    var keepUp: (SetupRoute) -> Void
    var hide: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Image(systemName: done ? "checkmark.circle.fill" : "checklist").foregroundStyle(done ? Color.urPositive : Color.urAccent).font(.subheadline)
                    .accessibilityHidden(true)
                Text(title).font(.headline).fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .accessibilityAddTraits(.isHeader)
                Button(action: hide) {
                    Image(systemName: "xmark").font(.footnote.weight(.bold)).foregroundStyle(Color.secondary).frame(width: 28, height: 28)
                }
                .buttonStyle(.borderless)
                .accessibilityLabel(done ? Text("Close") : Text("Hide setup"))
            }
            switch card {
            case .ready(let route):
                detail(route.ready.text)
                Button(route.ready.button) { keepUp(route) }.buttonStyle(.borderedProminent).controlSize(.small)
            case .steps(let left):
                detail(String(localized: "\(left.count) steps left", locale: .app))
                HStack(spacing: 16) {
                    Button("Continue") { proceed(left.first ?? 1) }.buttonStyle(.borderedProminent).controlSize(.small)
                    if noAccounts {
                        Button("Add an account myself", action: addAccount).font(.subheadline.weight(.semibold)).buttonStyle(.borderless)
                    }
                }
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.urAccent.opacity(0.08), in: RoundedRectangle(cornerRadius: 18, style: .continuous))
    }

    private var done: Bool { if case .ready = card { return true } else { return false } }
    private var title: String { done ? String(localized: "Your budget is ready.") : String(localized: "Finish setting up") }
    private func detail(_ text: String) -> some View {
        Text(text).font(.subheadline).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
    }
}
