import SwiftUI

/// Whether reviews suggest categories from past purchases, with what that means under it.
struct SuggestCategoriesToggle: View {
    @AppStorage(Filing.preference) private var mode = "smart"

    var body: some View {
        Toggle(isOn: Binding(get: { Filing.suggests(mode) }, set: { on in withAnimation(.snappy) { mode = on ? "smart" : "rules" } })) {
            VStack(alignment: .leading, spacing: 2) {
                Text("Suggest categories")
                Text("From what you chose for the same payee before. Payee rules always come first.")
                    .font(.footnote).foregroundStyle(Color.secondary)
            }
        }
    }
}

/// A purchase's category in a review, as its row in the register shows one: the chip, yellow while
/// it needs a category, and why it's that one beside it. The chip opens the picker; what past
/// purchases suggest but aren't sure of is a second chip that takes it with a tap.
struct FilingLine: View {
    @Environment(BudgetStore.self) private var store
    var filing: Filing
    var payee: String
    /// How many more of the same payee have no choice of their own, once one was made here.
    var more = 0
    var choose: () -> Void
    var take: (Filing.Suggestion) -> Void
    var useForMore: () -> Void = {}

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 6) { chips }
                VStack(alignment: .leading, spacing: 6) { chips }
            }
            if let offer = filing.offer {
                Text(offer.reason).font(.footnote).foregroundStyle(Color.secondary)
            }
            if more > 0 {
                Button(action: useForMore) {
                    Text("Use for \(more) more from this payee").font(.footnote.weight(.semibold)).foregroundStyle(Color.urAccent)
                        .frame(minHeight: 30).contentShape(Rectangle())
                }
                .buttonStyle(.borderless)
                .transition(.opacity)
            }
        }
    }

    @ViewBuilder private var chips: some View {
        let name = Self.name(filing.category, filing.child, store)
        Button(action: choose) {
            HStack(spacing: 5) {
                Text(name ?? String(localized: "Needs a category")).lineLimit(1)
                Image(systemName: "chevron.up.chevron.down").font(.caption2.weight(.bold)).opacity(0.6).accessibilityHidden(true)
            }
            .filingChip(ink: name == nil ? .urOnAttention : .primary, fill: name == nil ? .urAttention : .urZero)
        }
        .buttonStyle(.borderless)
        .accessibilityLabel(Text("Category for \(payee)"))
        .accessibilityValue(name ?? String(localized: "Needs a category"))
        if let offer = filing.offer, let offered = Self.name(offer.category, offer.child, store) {
            Button { take(offer) } label: {
                HStack(spacing: 5) {
                    Image(systemName: "checkmark").font(.caption.weight(.bold)).accessibilityHidden(true)
                    Text(offered).lineLimit(1)
                }
                .filingChip(ink: .urAccent, fill: .urAccent.opacity(0.12))
            }
            .buttonStyle(.borderless)
            .accessibilityLabel(Text(verbatim: String(localized: "Suggested") + ", " + offered))
        }
        if let reason = filing.reason {
            Text(reason).font(.footnote).foregroundStyle(Color.secondary).lineLimit(1)
        }
    }

    /// The category's name, or its subcategory's path; nil with none.
    @MainActor static func name(_ category: String, _ child: String?, _ store: BudgetStore) -> String? {
        if let child, let found = store.subcategories.get(child) { return store.subcategories.pathText(found) }
        return category.isEmpty ? nil : store.budget?.row("categories", id: category)?.text("name")
    }
}

private extension View {
    /// `TagChip`'s shape, tall enough to tap.
    func filingChip(ink: Color, fill: Color) -> some View {
        font(.subheadline.weight(.semibold)).foregroundStyle(ink)
            .padding(.horizontal, 9).frame(minHeight: 32)
            .background(fill, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
            .contentShape(Rectangle())
    }
}

/// A purchase whose category is being chosen: its place in the review and what it has now.
struct FilingAsk: Identifiable {
    var id: String
    var payee: String
    var filing: Filing
}

private struct FilingPicker: ViewModifier {
    @Binding var asking: FilingAsk?
    var allowsCreate: Bool
    var chosen: (FilingAsk, JSON) -> Void

    func body(content: Content) -> some View {
        content.sheet(item: $asking) { ask in
            NavigationStack {
                CategoryPicker(title: String(localized: "Category for \(ask.payee)"), selected: ask.filing.category,
                               // Only where there's something to leave out does the list offer none.
                               includeUncategorized: !ask.filing.category.isEmpty, includePayment: false, includeHidden: false, allowsCreate: allowsCreate,
                               children: ChildOffer(selected: ask.filing.child, eligible: true) { category, child in
                    done(ask, Filing.pick(category, child))
                }) { category in done(ask, Filing.pick(category)) }
                    .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { asking = nil } } }
            }
        }
    }

    private func done(_ ask: FilingAsk, _ pick: JSON) {
        asking = nil
        withAnimation(.snappy) { chosen(ask, pick) }
    }
}

extension View {
    /// The category picker for a review's purchase.
    func filingPicker(_ asking: Binding<FilingAsk?>, allowsCreate: Bool = false, chosen: @escaping (FilingAsk, JSON) -> Void) -> some View {
        modifier(FilingPicker(asking: asking, allowsCreate: allowsCreate, chosen: chosen))
    }
}

// MARK: Purchases already here

/// Purchases that need a category (the engine's `categoryReview`): each with the one its payee's
/// rule or past purchases suggest, ticked when that's sure. One button gives those ticked their
/// categories, as one change that Undo takes back.
struct NeedsCategoryView: View {
    /// Purchases handed to the assistant: it opens once this sheet has gone.
    var onAsk: (AssistantRequest) -> Void
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @AppStorage(Filing.preference) private var mode = "smart"
    @State private var page = Loaded<JSON>()
    @State private var picks: [String: JSON] = [:]
    /// Ticked or not by hand; a row with a category is ticked until then.
    @State private var ticks: [String: Bool] = [:]
    @State private var asking: FilingAsk?
    @State private var saving = false
    @State private var problem: String?

    private struct Item: Identifiable {
        var id: String
        var payee: String
        /// Shared by the purchases one choice may reach; empty for a payment processor's.
        var group: String
        var date: String
        var amount: Int64
        var filing: Filing
        /// Something was suggested when the page opened, so its place doesn't change as it's filed.
        var suggested: Bool
        var on: Bool
    }

    private var items: [Item] {
        let suggests = Filing.suggests(mode)
        return page.value?.rows("items").map { row in
            let id = row.text("id")
            let filing = Filing(source: row, suggestion: row["suggestion"], pick: picks[id], suggests: suggests)
            let first = Filing(source: row, suggestion: row["suggestion"], pick: nil, suggests: suggests)
            return Item(id: id, payee: row.text("payee"), group: row.text("group"), date: row.text("date"), amount: row.long("amount"), filing: filing,
                        suggested: first.origin != .none || first.offer != nil, on: filing.origin != .none && ticks[id] != false)
        } ?? []
    }

    var body: some View {
        let items = items
        let suggested = items.filter(\.suggested), others = items.filter { !$0.suggested }
        let total = page.value.map { Int($0.long("total")) } ?? 0
        AppList {
            if let failed = problem ?? page.error { FormErrorView(message: failed) }
            if page.value != nil && items.isEmpty {
                Section {
                    EmptyState(title: String(localized: "Every purchase has a category"), detail: "", symbol: "checkmark.circle")
                        .listRowBackground(Color.clear)
                }
            }
            if !suggested.isEmpty { Section { ForEach(suggested) { row($0, in: items) } } header: { header(String(localized: "Suggested"), suggested) } }
            if !others.isEmpty {
                Section {
                    ForEach(others) { row($0, in: items) }
                } header: {
                    header(suggested.isEmpty ? String(localized: "Needs a category") : String(localized: "No suggestion"), others)
                } footer: {
                    if total > items.count { Text("Showing the newest \(items.count.formatted(.number.locale(.app))) of \(total.formatted(.number.locale(.app))).") }
                }
            }
            let left = items.filter { $0.filing.origin == .none }
            if !left.isEmpty {
                Section {
                    Button { ask(left) } label: {
                        Label {
                            VStack(alignment: .leading, spacing: 2) {
                                Text("Categorize with the assistant")
                                Text("Opens the assistant with these purchases. Nothing is sent until you press Send.").font(.footnote).foregroundStyle(Color.secondary)
                            }
                        } icon: { Image(systemName: "sparkles") }
                    }
                }
            }
            if page.value != nil { Section { SuggestCategoriesToggle() } }
        }
        .groupedList()
        .navigationTitle("Needs a category")
        .inlineTitle()
        .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Close") { dismiss() }.disabled(saving) } }
        .safeAreaInset(edge: .bottom) { foot(items.filter(\.on)) }
        .interactiveDismissDisabled(saving)
        .pageProgress(page)
        .loadPage("filing.review", version: store.revision, into: $page) { try await store.query("categoryReview") }
        .filingPicker($asking, allowsCreate: true) { ask, pick in
            picks[ask.id] = pick
            ticks[ask.id] = nil
        }
    }

    private func header(_ title: String, _ rows: [Item]) -> some View {
        let able = rows.filter { $0.filing.origin != .none }
        let all = !able.isEmpty && able.allSatisfy(\.on)
        return HStack {
            Text(title)
            Spacer(minLength: 8)
            if able.count > 1 {
                Button(all ? String(localized: "Select none") : String(localized: "Select all")) { for row in able { ticks[row.id] = !all } }
                    .font(.footnote.weight(.semibold)).textCase(nil)
            }
        }
    }

    private func row(_ item: Item, in items: [Item]) -> some View {
        let same = picks[item.id] == nil || item.filing.origin == .none || item.group.isEmpty ? [] : items.filter { $0.id != item.id && $0.group == item.group && picks[$0.id] == nil }
        return HStack(alignment: .top, spacing: 12) {
            Button { tick(item) } label: {
                Image(systemName: item.on ? "checkmark.circle.fill" : "circle").font(.title3)
                    .foregroundStyle(item.on ? Color.urAccent : Color.secondary)
                    .contentTransition(.symbolEffect(.replace))
            }
            .buttonStyle(.borderless)
            .accessibilityLabel(Text(item.payee)).accessibilityValue(spokenMoney(item.amount, store.currency))
            .accessibilityAddTraits(item.on ? .isSelected : [])
            VStack(alignment: .leading, spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(alignment: .firstTextBaseline, spacing: 10) {
                        Text(item.payee).font(.body.weight(.semibold)).lineLimit(2)
                        Spacer(minLength: 0)
                        Text(amounts: money(item.amount, store.currency)).font(.body.weight(.semibold)).monospacedDigit().lineLimit(1)
                    }
                    Text(Money.date(item.date)).font(.footnote).foregroundStyle(Color.secondary)
                }
                FilingLine(filing: item.filing, payee: item.payee, more: same.count) {
                    asking = FilingAsk(id: item.id, payee: item.payee, filing: item.filing)
                } take: { offer in
                    withAnimation(.snappy) { picks[item.id] = offer.pick; ticks[item.id] = nil }
                } useForMore: {
                    withAnimation(.snappy) { for other in same { picks[other.id] = picks[item.id]; ticks[other.id] = nil } }
                }
            }
        }
        .padding(.vertical, 4)
        .contentShape(Rectangle())
        .onTapGesture { tick(item) }
        .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] }
        .heldStill(page.held || saving)
    }

    /// Ticks a row that has a category; one that doesn't takes what's offered, or asks for one.
    private func tick(_ item: Item) {
        if item.filing.origin != .none { withAnimation(.snappy(duration: 0.2)) { ticks[item.id] = !item.on } }
        else if let offer = item.filing.offer { withAnimation(.snappy) { picks[item.id] = offer.pick; ticks[item.id] = nil } }
        else { asking = FilingAsk(id: item.id, payee: item.payee, filing: item.filing) }
    }

    @ViewBuilder private func foot(_ chosen: [Item]) -> some View {
        if page.value?.rows("items").isEmpty == false {
            Button { save(chosen) } label: {
                SlowSpinner(busy: saving, tint: .white) {
                    Text(chosen.isEmpty ? String(localized: "Choose a category") : String(localized: "Categorize \(chosen.count) purchases", locale: .app))
                        .contentTransition(.numericText(value: Double(chosen.count)))
                }
                .fontWeight(.semibold).frame(maxWidth: .infinity, minHeight: 34)
            }
            .buttonStyle(.borderedProminent)
            .disabled(chosen.isEmpty || !page.current)
            .lockedWhileSaving(saving)
            .padding()
            .background(.bar)
        }
    }

    private func save(_ chosen: [Item]) {
        let edits = Filing.edits(chosen.map { ($0.id, $0.filing) })
        attempt($problem, saving: $saving) {
            try await store.committing(edits.map { ("workflow", ["action": $0]) })
            store.showToast(String(localized: "Categorized \(transactionCount(chosen.count))."), undo: true)
            dismiss()
        }
    }

    /// Opens the assistant with the purchases still without a category; the person sends it.
    private func ask(_ left: [Item]) {
        let request = AssistantRequest(page: "transactions", text: String(localized: "Suggest categories for these purchases. Use my previous choices and flag uncertain suggestions. Do not approve transactions."),
                                       selected: left.map(\.id))
        onAsk(request)
        dismiss()
    }
}

/// "Needs a category" in a sheet. What it hands to the assistant waits until the sheet has gone,
/// as only one can be up at a time.
private struct NeedsCategorySheet: ViewModifier {
    @Binding var shown: Bool
    @State private var request: AssistantRequest?

    func body(content: Content) -> some View {
        content.sheet(isPresented: $shown, onDismiss: ask) {
            NavigationStack { NeedsCategoryView { request = $0 } }
        }
    }

    private func ask() {
        guard let request else { return }
        self.request = nil
        if !AppActions.shared.openBeside(request) { AppActions.shared.asking = request }
    }
}

extension View {
    func needsCategorySheet(_ shown: Binding<Bool>) -> some View { modifier(NeedsCategorySheet(shown: shown)) }
}

/// How many purchases need a category, and how many of them have one suggested: for the places
/// that lead to `NeedsCategoryView`. Reads nothing while `wanted` is false.
struct FilingCounts: Equatable {
    var total = 0
    var suggested = 0
}

private struct FilingCountReader: ViewModifier {
    @Environment(BudgetStore.self) private var store
    @AppStorage(Filing.preference) private var mode = "smart"
    var wanted: Bool
    @Binding var counts: FilingCounts
    @State private var page = Loaded<JSON>()

    func body(content: Content) -> some View {
        let now = found
        content
            .loadPage("filing.count", scope: wanted, version: store.revision, into: $page) { [wanted] in
                wanted ? try await store.query("categoryReview") : .null
            }
            .onChange(of: now, initial: true) { _, now in withAnimation(.snappy) { counts = now } }
    }

    private var found: FilingCounts {
        guard wanted, let value = page.value else { return FilingCounts() }
        let suggests = Filing.suggests(mode)
        return FilingCounts(total: Int(value.long("total")), suggested: value.rows("items").count {
            !$0.text("categoryId").isEmpty || suggests && !$0["suggestion"].isNull
        })
    }
}

extension View {
    func filingCounts(_ counts: Binding<FilingCounts>, wanted: Bool) -> some View {
        modifier(FilingCountReader(wanted: wanted, counts: counts))
    }
}
