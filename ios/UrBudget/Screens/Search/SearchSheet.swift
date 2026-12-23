import SwiftUI

/// Search UrBudget (Request 57): the field pinned at the top with Close, the scopes, and the
/// results — the best match first (an answer, a choice, or the top row), then up to three rows per
/// group that expand in place, each with a separate Related control. Before anything is typed it
/// shows where to go; it tells loading, no matches and an unavailable source apart and never says
/// all clear from a partial one. Amounts follow Hide amounts before the first frame.
struct SearchSheet: View {
    var host: SearchHost
    @Environment(BudgetStore.self) private var store
    @FocusState private var fieldFocused: Bool
    /// Waiting for a first page, or a group still loading, has lasted a moment: only then a spinner.
    @State private var slow = false

    private var session: SearchSession { host.session }

    var body: some View {
        VStack(spacing: 0) {
            header
            Divider()
            ScrollViewReader { reader in
                AppList {
                    content
                }
                .groupedList()
                .scrollDismissesKeyboard(.interactively)
                .onAppear { if let anchor = session.anchor { reader.scrollTo(anchor, anchor: .top) } }
            }
        }
        .background(Color.groupedBackground)
        // Covered while the app isn't in front (the app switcher's picture), whatever the masking.
        .overlay { if session.covered { SearchCover() } }
        .whenSlow(waiting, $slow)
        .onAppear { fieldFocused = true }
        // ⌘K again focuses the field. Escape is Back, from the sheet's controller (`SearchSheetController`).
        .background {
            Button("") { fieldFocused = true }.keyboardShortcut("k", modifiers: .command).hidden()
        }
        .environment(\.layoutDirection, AppLanguage.isRightToLeft ? .rightToLeft : .leftToRight)
    }

    // MARK: Field, scopes and chips

    private var header: some View {
        VStack(spacing: 10) {
            HStack(spacing: 10) {
                // Drawn as the register's field (`SearchField`): a capsule 40 points high.
                let prompt = session.scope == .learn ? String(localized: "Search Learn") : String(localized: "Search UrBudget")
                HStack(spacing: 8) {
                    Image(systemName: "magnifyingglass").foregroundStyle(Color.secondary).accessibilityHidden(true)
                    TextField(prompt, text: Bindable(session).text)
                        .focused($fieldFocused)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .submitLabel(.search)
                        .onSubmit(openBest)
                        .accessibilityLabel(Text(prompt))
                    if !session.text.isEmpty {
                        Button { session.text = "" } label: {
                            Image(systemName: "xmark.circle.fill").foregroundStyle(Color.secondary)
                                .frame(width: 30, height: 30)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(Text("Clear search"))
                    }
                }
                .padding(.leading, 12)
                .padding(.trailing, session.text.isEmpty ? 12 : 4)
                .frame(minHeight: 40)
                .background(Color.secondary.opacity(0.14), in: Capsule())
                Button("Close") { host.close() }
                    .font(.body.weight(.semibold))
                    .frame(minWidth: 44, minHeight: 44)
            }
            SearchScopeChips(scopes: Self.scopes(budgetOpen: session.budgetOpen), selected: session.scope) { session.scope = $0 }
            if !session.chips.isEmpty {
                ScrollView(.horizontal) {
                    HStack(spacing: 8) {
                        ForEach(session.chips, id: \.self) { chip in
                            Button { session.remove(chip) } label: {
                                HStack(spacing: 4) {
                                    Text(SearchWords.chip(chip, budget: store.budget)).lineLimit(1)
                                    Image(systemName: "xmark").font(.caption2.weight(.bold))
                                }
                                .font(.subheadline)
                                .padding(.horizontal, 10).frame(minHeight: 32)
                                .background(Color.urAccent.opacity(0.14), in: Capsule())
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel(Text("Remove filter \(SearchWords.chip(chip, budget: store.budget))"))
                        }
                    }
                }
                .scrollIndicators(.hidden)
                .bleedsToEdges()
            }
        }
        .padding(.horizontal, 16)
        .padding(.top, 12)
        .padding(.bottom, 10)
    }

    /// The scope chips offered: with no budget open (Welcome, an empty library) there are no
    /// transactions or budget to narrow to, so only All, Go to and Learn.
    static func scopes(budgetOpen: Bool) -> [SearchScope] {
        budgetOpen ? SearchScope.allCases : SearchScope.allCases.filter { $0 != .transactions && $0 != .budget }
    }

    static func title(_ scope: SearchScope) -> String {
        switch scope {
        case .all: return String(localized: "search.scope.all", defaultValue: "All", comment: "Search scope: everything.")
        case .transactions: return String(localized: "Transactions")
        case .budget: return String(localized: "Budget")
        case .goTo: return String(localized: "search.scope.goTo", defaultValue: "Go to", comment: "Search scope: reports, settings and actions.")
        case .learn: return String(localized: "Learn")
        }
    }

    // MARK: Results

    @ViewBuilder private var content: some View {
        switch session.status {
        case .unavailable:
            Section {
                EmptyState(title: String(localized: "Search isn't available"),
                           detail: String(localized: "Something went wrong while searching. Try again."),
                           symbol: "magnifyingglass", action: String(localized: "Try again")) {
                    if let environment = host.environment() { session.retry(environment) }
                }
            }
            .plainRow()
        default:
            if session.text.isEmpty && session.link == nil && session.chips.isEmpty {
                zeroQuery
            } else if let page = session.page {
                results(page)
            } else {
                // Says nothing for a quick reply, then the shared row once it's slow.
                Section { if slow { ProgressRow("Searching…") } }
            }
        }
    }

    /// Something asked for hasn't come: the first page, or a group the page says is loading.
    private var waiting: Bool {
        let asked = !(session.text.isEmpty && session.link == nil && session.chips.isEmpty)
        guard let page = session.page else { return asked }
        return page.groups.contains { $0.state == .loading }
    }

    /// Before typing: where to go from here, and the contextual explanation where there's one.
    /// No history of what was searched before.
    @ViewBuilder private var zeroQuery: some View {
        let origin = session.origin
        if session.scope == .learn {
            // Learn on its own (Help's "Search Learn"): lessons, words and tours as they're typed.
            Section {
                shortcut("learn.startHere", String(localized: "Start here"), "graduationcap")
                shortcut("learn.home", String(localized: "Learn"), "book")
                if store.budget != nil { shortcut("learn.checkin", String(localized: "Weekly check-in"), "checklist") }
            } header: {
                Text("Go to")
            } footer: {
                Text("Type a word to find lessons, words from the glossary and tours.")
            }
        } else {
            zeroQueryAll(origin)
        }
    }

    @ViewBuilder private func zeroQueryAll(_ origin: SearchOrigin?) -> some View {
        Section {
            if store.budget != nil {
                if let category = origin?.categoryId, !category.isEmpty {
                    shortcut("budget.explain", String(localized: "How this category adds up"), "function",
                             args: SearchDestinationArgs(categoryId: category, month: store.month))
                }
                shortcut("transactions.add", String(localized: "Add transaction"), "plus.circle")
                shortcut("schedules.list", String(localized: "Scheduled"), "calendar.badge.clock")
                shortcut("learn.checkin", String(localized: "Weekly check-in"), "checklist")
                shortcut("learn.home", String(localized: "Learn"), "graduationcap")
            } else {
                shortcut("library.create", String(localized: "New budget"), "plus.square.on.square")
                shortcut("learn.startHere", String(localized: "Start here"), "graduationcap")
                shortcut("learn.home", String(localized: "Learn"), "book")
            }
        } header: {
            Text("Go to")
        }
    }

    private func shortcut(_ key: String, _ title: String, _ symbol: String, args: SearchDestinationArgs = SearchDestinationArgs()) -> some View {
        Button { host.open(SearchDestinationWire(key: key, args: args)) } label: {
            Label(title, systemImage: symbol).frame(maxWidth: .infinity, minHeight: 36, alignment: .leading).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    @ViewBuilder private func results(_ page: SearchPageWire) -> some View {
        interpretation(page)
        suggestions(page)
        sourceNotices(page)
        if let best = page.best {
            Section {
                SearchBestView(hit: best, host: host, currency: store.currency, budget: store.budget)
            } header: {
                Text("Best match")
            }
        }
        ForEach(page.groups.filter { !$0.hits.isEmpty || $0.state != .complete }) { group in
            groupSection(group)
        }
        if Self.showsNoMatches(page, budgetOpen: session.budgetOpen) {
            noMatches(page)
        }
    }

    /// Nothing matched, and nothing is still on its way: while a source is loading its own notice
    /// says so ("Searching your budget…"), not "couldn't be searched" beside it.
    nonisolated static func showsNoMatches(_ page: SearchPageWire, budgetOpen: Bool) -> Bool {
        page.best == nil && page.groups.allSatisfy { $0.hits.isEmpty }
            && !page.unanswered(budgetOpen: budgetOpen).contains { $0.state == .loading }
    }

    /// A group's "Show all": not the transactions' when their "See all matching transactions"
    /// (the register, every one of them) is there.
    nonisolated static func offersShowAll(_ group: SearchGroup) -> Bool {
        group.more && !(group.kind == .transactions && group.seeAll != nil)
    }

    /// What was understood, with a period's two endpoints.
    @ViewBuilder private func interpretation(_ page: SearchPageWire) -> some View {
        let words = SearchWords.interpretation(page.interpretation, budget: store.budget)
        if !words.isEmpty {
            Section {
                Text(words).font(.subheadline).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
            }
            .plainRow(vertical: 4)
            .listRowBackground(Color.clear)
        }
    }

    /// Never applied without a choice.
    @ViewBuilder private func suggestions(_ page: SearchPageWire) -> some View {
        if !page.suggestions.isEmpty {
            Section {
                ForEach(Array(page.suggestions.enumerated()), id: \.offset) { _, suggestion in
                    if let words = SearchWords.suggestion(suggestion, monthFirst: store.monthFirst, budget: store.budget) {
                        Button { session.choose(suggestion) } label: {
                            Label(words, systemImage: "wand.and.stars").frame(maxWidth: .infinity, minHeight: 36, alignment: .leading)
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
        }
    }

    /// Loading, partial and unavailable sources, each said apart.
    @ViewBuilder private func sourceNotices(_ page: SearchPageWire) -> some View {
        // With no budget open there's no budget to search: nothing is missing or to try again.
        let missing = page.unanswered(budgetOpen: session.budgetOpen)
        let budget = missing.first { $0.source == .budget }?.state ?? .complete
        let attention = missing.first { $0.source == .attention }?.state ?? .complete
        // Each a card of its own, as the interpretation's line sits bare: not a card in the row's card.
        if budget == .loading {
            Section { Notice(text: String(localized: "Searching your budget…"), tone: "info", icon: "hourglass") }
                .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
        } else if budget == .unavailable {
            Section { SearchBudgetUnavailable { session.ask() } }
                .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
        } else if budget == .partial || attention == .partial {
            Section { Notice(text: String(localized: "Some results may be missing."), tone: "info", icon: "info.circle.fill") }
                .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
        }
    }

    @ViewBuilder private func noMatches(_ page: SearchPageWire) -> some View {
        let partial = !page.unanswered(budgetOpen: session.budgetOpen).isEmpty
        Section {
            if partial {
                // Never an all-clear from a source that didn't answer in full.
                EmptyState(title: String(localized: "No matches so far"), detail: String(localized: "Some of your budget couldn't be searched."),
                           symbol: "magnifyingglass", action: String(localized: "Try again")) { session.ask() }
            } else if !session.chips.isEmpty {
                EmptyState(title: String(localized: "No matches"), detail: String(localized: "Nothing matches with these filters."),
                           symbol: "magnifyingglass", action: String(localized: "Remove filters")) {
                    for chip in session.chips { session.remove(chip) }
                }
            } else if session.scope != .all {
                EmptyState(title: String(localized: "No matches"), detail: String(localized: "Nothing here matches. Other groups might."),
                           symbol: "magnifyingglass", action: String(localized: "Search all groups")) { session.scope = .all }
            } else {
                EmptyState(title: String(localized: "No matches"), detail: String(localized: "Try other words, or fewer of them."), symbol: "magnifyingglass")
            }
        }
        .plainRow()
    }

    @ViewBuilder private func groupSection(_ group: SearchGroup) -> some View {
        Section {
            ForEach(group.hits) { hit in
                SearchRowView(hit: hit, host: host, currency: store.currency, budget: store.budget)
                    .id(hit.key)
            }
            if group.state == .loading {
                if slow { ProgressRow("Searching…") }
            } else if group.state == .unavailable {
                Text("Can't be searched right now").foregroundStyle(Color.secondary)
            }
            if Self.offersShowAll(group) && session.expanded != group.kind {
                Button { session.expand(group.kind) } label: {
                    Text(group.total.map { String(localized: "Show all \($0)", locale: .app) } ?? String(localized: "Show more"))
                        .font(.subheadline.weight(.semibold)).foregroundStyle(Color.urAccent)
                        .frame(maxWidth: .infinity, minHeight: 36, alignment: .leading)
                }
                .buttonStyle(.plain)
            } else if session.expanded == group.kind && session.hasMore {
                // "Show all" comes 50 rows at a time: the next ones under these.
                Button { session.more() } label: {
                    Text("Show more")
                        .font(.subheadline.weight(.semibold)).foregroundStyle(Color.urAccent)
                        .frame(maxWidth: .infinity, minHeight: 36, alignment: .leading)
                }
                .buttonStyle(.plain)
            }
            if group.kind == .transactions, let all = group.seeAll {
                Button { host.open(all) } label: {
                    Text(group.total.map { String(localized: "See all \($0) matching transactions", locale: .app) } ?? String(localized: "See all matching transactions"))
                        .font(.subheadline.weight(.semibold)).foregroundStyle(Color.urAccent)
                        .frame(maxWidth: .infinity, minHeight: 36, alignment: .leading)
                }
                .buttonStyle(.plain)
            }
        } header: {
            Text(SearchWords.group(group.kind))
        }
    }

    private func openBest() {
        // Composition (Japanese, Chinese) finishes before Return reaches here: the field's own submit.
        guard let destination = session.page?.best?.destination ?? session.page?.groups.first?.hits.first?.destination else { return }
        host.open(destination)
    }
}

/// A scope or filter choice.
/// The scope chips, the selected one scrolled into view when the sheet opens and when it changes.
private struct SearchScopeChips: View {
    var scopes: [SearchScope]
    var selected: SearchScope
    var choose: (SearchScope) -> Void

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView(.horizontal) {
                HStack(spacing: 8) {
                    ForEach(scopes, id: \.self) { scope in
                        SearchChipButton(title: SearchSheet.title(scope), selected: selected == scope) { choose(scope) }.id(scope)
                    }
                }
            }
            .scrollIndicators(.hidden)
            .bleedsToEdges()
            .onAppear { proxy.scrollTo(selected) }
            .onChange(of: selected) { _, scope in withAnimation { proxy.scrollTo(scope) } }
        }
    }
}

private extension View {
    /// A row that scrolls sideways inside the header's 16-point margins: it scrolls on to the
    /// screen's edges, so a chip isn't cut off short of them, and still starts at the margin.
    func bleedsToEdges() -> some View {
        contentMargins(.horizontal, 16, for: .scrollContent).padding(.horizontal, -16)
    }
}

/// The budget source didn't answer. A budget a newer UrBudget made (the library's `updateRequired`,
/// as the engine reads it) says to update, as the library does: trying again won't help there.
private struct SearchBudgetUnavailable: View {
    var retry: () -> Void
    @Environment(BudgetStore.self) private var store
    @State private var newer = false

    var body: some View {
        Group {
            if newer {
                Notice(text: String(localized: "Update UrBudget on this device to search this budget. Other results are shown.",
                                    comment: "Search UrBudget (Request 57): the budget couldn't be searched because a newer UrBudget made it; trying again won't help."),
                       tone: "attention", icon: "exclamationmark.triangle.fill")
            } else {
                Notice(text: String(localized: "Your budget can't be searched right now. Other results are shown."), tone: "attention",
                       icon: "exclamationmark.triangle.fill", action: String(localized: "Try again"), onAction: retry)
            }
        }
        .task(id: store.budgetKey) {
            guard let id = store.budgetKey else { return }
            newer = (try? await store.listBudgets())?.contains { $0.text("id") == id && $0.flag("updateRequired") } ?? false
        }
    }
}

struct SearchChipButton: View {
    var title: String
    var selected: Bool
    var action: () -> Void

    var body: some View {
        Button(action: action) {
            Text(title)
                .font(.subheadline.weight(selected ? .semibold : .regular))
                .foregroundStyle(selected ? Color.urOnSolid : Color.primary)
                .padding(.horizontal, 14)
                .frame(minHeight: 34)
                .background(selected ? Color.urAccent : Color(uiColor: .tertiarySystemFill), in: Capsule())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? [.isSelected, .isButton] : .isButton)
    }
}

/// The best match: an answer with its evidence and the way to how it adds up, a choice between
/// records (the rest of the results stay below), or the top row.
struct SearchBestView: View {
    var hit: SearchHit
    var host: SearchHost
    var currency: String
    var budget: JSON?

    var body: some View {
        if let answer = hit.answer {
            SearchAnswerView(hit: hit, answer: answer, host: host, currency: currency, budget: budget)
        } else if !hit.choices.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                Text(hit.title).font(.headline)
                Text("Which one?").font(.subheadline).foregroundStyle(Color.secondary)
            }
            ForEach(hit.choices) { choice in
                SearchRowView(hit: choice, host: host, currency: currency, budget: budget)
            }
        } else {
            SearchRowView(hit: hit, host: host, currency: currency, budget: budget)
        }
    }
}

/// An answer: its subject and period, the short sentence with its figures (masked while amounts
/// are hidden, each revealed on its own), and its evidence.
struct SearchAnswerView: View {
    var hit: SearchHit
    var answer: SearchAnswer
    var host: SearchHost
    var currency: String
    var budget: JSON?

    var body: some View {
        let revealed = host.session.isRevealed(hit.key)
        let sentence = SearchWords.answer(answer, currency: currency, budget: budget, masked: AmountPrivacy.shared.hidden && !revealed)
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline) {
                Text(sentence.shown)
                    .font(.title3.weight(.semibold))
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityLabel(Text(sentence.spoken))
                Spacer(minLength: 4)
                if AmountPrivacy.shared.hidden {
                    Button { host.session.toggleReveal(hit.key) } label: { Image(systemName: revealed ? "eye.slash" : "eye") }
                        .buttonStyle(.borderless)
                        .frame(minWidth: 44, minHeight: 44)
                        .accessibilityLabel(Text(revealed ? "Hide amounts" : "Show amounts"))
                }
            }
            if let period = answer.period {
                Text(SearchWords.period(period)).font(.subheadline).foregroundStyle(Color.secondary)
            }
            if answer.partial {
                Label("Based on part of your budget", systemImage: "exclamationmark.triangle").font(.footnote).foregroundStyle(Color.urWarning)
            }
        }
        .padding(.vertical, 4)
        if let destination = hit.destination {
            Button { host.open(destination) } label: {
                Text(SearchWords.evidence(answer)).font(.subheadline.weight(.semibold)).foregroundStyle(Color.urAccent)
                    .frame(maxWidth: .infinity, minHeight: 36, alignment: .leading).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
        }
        ForEach(Array(hit.related.enumerated()), id: \.offset) { _, related in
            SearchRelatedButton(related: related, host: host)
        }
    }
}

/// One row: a single target with its type, title and a short detail; Related beside it.
struct SearchRowView: View {
    var hit: SearchHit
    var host: SearchHost
    var currency: String
    var budget: JSON?

    var body: some View {
        let open = host.session.relatedOpen.contains(hit.key)
        HStack(spacing: 8) {
            Button {
                host.session.anchor = hit.key
                if let destination = hit.destination { host.open(destination) }
            } label: {
                HStack(alignment: .center, spacing: 12) {
                    Image(systemName: SearchWords.symbol(hit.kind)).foregroundStyle(Color.urAccent).frame(width: 24).accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(hit.title).font(.body).foregroundStyle(Color.primary).fixedSize(horizontal: false, vertical: true)
                        let detail = SearchWords.detail(hit, budget: budget, hidden: AmountPrivacy.shared.hidden)
                        if !detail.isEmpty {
                            Text(detail).font(.footnote).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    Spacer(minLength: 4)
                    if let amount = hit.fields.amount ?? hit.fields.available {
                        AmountText(amount, currency).font(.body.monospacedDigit()).foregroundStyle(Color.primary)
                    }
                }
                .frame(minHeight: 44)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityHint(Text(SearchWords.kind(hit.kind)))
            if !hit.related.isEmpty {
                Button { host.session.toggleRelated(hit.key) } label: {
                    Image(systemName: open ? "chevron.up.circle.fill" : "ellipsis.circle").font(.title3)
                }
                .buttonStyle(.borderless)
                .frame(minWidth: 44, minHeight: 44)
                .accessibilityLabel(Text("Related"))
                .accessibilityValue(Text(open ? "Expanded" : "Collapsed"))
            }
        }
        if open {
            ForEach(Array(hit.related.enumerated()), id: \.offset) { _, related in
                SearchRelatedButton(related: related, host: host).padding(.leading, 36)
            }
        }
    }
}

/// A Related link: another destination, or a follow-up that runs as a query.
struct SearchRelatedButton: View {
    var related: SearchRelated
    var host: SearchHost

    var body: some View {
        Button {
            if let link = related.link { host.session.follow(link) } else if let destination = related.destination { host.open(destination) }
        } label: {
            Label(SearchWords.related(related), systemImage: related.link != nil ? "arrow.turn.down.right" : "arrow.forward.circle")
                .font(.subheadline)
                .foregroundStyle(Color.urAccent)
                .frame(maxWidth: .infinity, minHeight: 36, alignment: .leading)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

/// What covers search while the app isn't in front.
struct SearchCover: View {
    var body: some View {
        ZStack {
            Color(.systemBackground).ignoresSafeArea()
            Image("Logo").resizable().scaledToFit().frame(width: 72, height: 72).accessibilityHidden(true)
        }
        .accessibilityElement()
        .accessibilityLabel(Text("Search is hidden"))
    }
}

/// The magnifier on Welcome's bar, with no budget open (Request 57): its outermost trailing item
/// (top-left in Arabic), 44 by 44. A budget's pages have none (Request 70): More has the field.
struct SearchBarButton: ToolbarContent {
    var page: String

    var body: some ToolbarContent {
        // The pinned placement is in the iOS 27 SDK (Xcode 27.1, Swift 6.4); an older Xcode has no
        // such member, and builds the plain trailing item (UI/Fold.swift guards the hinge the same way).
        #if compiler(>=6.4)
        if #available(iOS 27.0, *) {
            // Pinned: when the bar runs out of room the other items overflow first and the
            // magnifier stays the outermost trailing item.
            ToolbarItem(placement: .topBarPinnedTrailing) { SearchLauncher(page: page) }
        } else {
            ToolbarItem(placement: .trailingBar) { SearchLauncher(page: page) }
        }
        #else
        ToolbarItem(placement: .trailingBar) { SearchLauncher(page: page) }
        #endif
    }
}

/// The magnifier itself.
struct SearchLauncher: View {
    var page: String
    @Environment(\.searchHost) private var host

    var body: some View {
        Button { host?.open(page: page) } label: {
            Image(systemName: "magnifyingglass").frame(minWidth: 44, minHeight: 44).contentShape(Rectangle())
        }
        .accessibilityLabel(Text("Search UrBudget"))
        .accessibilityIdentifier("searchUrBudget")
        .disabled(host == nil)
    }
}

/// Search UrBudget's field at the top of More (Request 70), in place of a magnifier on each
/// page's bar. It's iOS's own search field, so it looks as a list's does at every text size, in
/// every language and appearance; a tap opens Search UrBudget, as ⌘K does, and nothing is typed in it.
struct SearchUrBudgetField: View {
    var page: String
    @Environment(\.searchHost) private var host

    var body: some View {
        SearchFieldFace(prompt: String(localized: "Search UrBudget")) { host?.open(page: page) }
            // The bar sets its field 8 points in from its edges: drawn that much wider than the
            // row, the field lines up with the cards under it, as a list's own search field does.
            .padding(.horizontal, -8)
            .disabled(host == nil)
    }
}

/// A `UISearchBar` that never takes the keyboard: beginning to edit opens instead.
private struct SearchFieldFace: UIViewRepresentable {
    var prompt: String
    var open: () -> Void

    func makeCoordinator() -> Coordinator { Coordinator(open: open) }

    func makeUIView(context: Context) -> UISearchBar {
        let bar = UISearchBar()
        bar.searchBarStyle = .minimal
        bar.placeholder = prompt
        bar.delegate = context.coordinator
        bar.searchTextField.accessibilityIdentifier = "searchUrBudget"
        // As tall as the field needs, never stretched by the row.
        bar.setContentHuggingPriority(.required, for: .vertical)
        return bar
    }

    func updateUIView(_ bar: UISearchBar, context: Context) {
        bar.placeholder = prompt
        context.coordinator.open = open
    }

    @MainActor final class Coordinator: NSObject, UISearchBarDelegate {
        var open: () -> Void

        init(open: @escaping () -> Void) { self.open = open }

        func searchBarShouldBeginEditing(_ searchBar: UISearchBar) -> Bool {
            open()
            return false
        }
    }
}
