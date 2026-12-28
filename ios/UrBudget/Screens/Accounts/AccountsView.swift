import SwiftUI

/// One account as its row shows it.
private struct AccountLine: Identifiable {
    var id: String
    var account: JSON
    var name: String
    var subtitle: String
    var balance: Int64
    var balanceText: String
    var approvals: Int
    var needsCategory: Int
    var inNetWorth: Bool
    var archived: Bool
    var loan: Bool
    /// Its Make a payment: an open card in the budget with its payment category.
    var card: Bool
    /// The type its form opens on.
    var editingType: String
}

private struct AccountSection: Identifiable {
    var id: String
    var name: String
    var lines: [AccountLine]
    /// The engine's total for the kind (`accountTotals`), nil before the month's figures are known.
    var total: Int64?
}

/// The engine's sections and what each account is for (`accounts`), with the month's balances and
/// the badges.
private func accountSections(budget: JSON, summary: JSON?, needs: Uncategorized.Counts?, accounts: AccountsRead) -> [AccountSection] {
    let currency = budget.text("currency")
    var balances: [String: Int64]?
    if let summary {
        var values: [String: Int64] = [:]
        for row in summary.rows("accounts") { values[row.text("id")] = row.long("balance") }
        balances = values
    }
    let badges = AccountBadges(budget: budget, needs: needs)
    let records = Dictionary(budget.rows("accounts").map { ($0.text("id"), $0) }, uniquingKeysWith: { first, _ in first })
    func line(_ id: String) -> AccountLine? {
        guard let view = accounts.account(id), let account = records[id] else { return nil }
        let balance = balances?[id] ?? account.long("openingBalance")
        return AccountLine(id: id, account: account, name: account.text("name"),
                           subtitle: AccountTypes.label(view.type) + (view.inNetWorth ? "" : " · " + String(localized: "Not in net worth")),
                           balance: balance, balanceText: balances == nil ? "—" : money(balance, currency),
                           approvals: badges.approvals[id] ?? 0, needsCategory: badges.uncategorized[id] ?? 0,
                           inNetWorth: view.inNetWorth, archived: view.archived,
                           // A tracked debt of a loan type, or one with details saved: never an imported tracking card.
                           loan: view.loanCapable, card: view.cardDestination, editingType: view.editingType)
    }
    let names = ["cash": String(localized: "Cash"), "credit": String(localized: "Credit"),
                 "tracking": String(localized: "Tracking"), "closed": String(localized: "Closed")]
    // Accounts left out of net worth are left out of the totals too, as in the sidebar.
    let totals = summary?["accountTotals"]
    return accounts.sections.map { section in
        AccountSection(id: section.id, name: names[section.id] ?? section.id, lines: section.accountIds.compactMap(line),
                       total: totals.map { $0.long(section.id) })
    }
}

/// What the Accounts page shows: net worth (nil before the month's figures are known) and the sections.
struct AccountsModel {
    fileprivate var netWorth: Int64?
    fileprivate var sections: [AccountSection]

    /// Worked out from the budget as it stands, the engine's accounts read for it and its
    /// Needs-a-category set; the approval badges read every transaction, so off the main thread.
    static func make(budget: JSON?, summary: JSON?, needs: Uncategorized.Counts?, accounts: AccountsRead?) -> AccountsModel {
        guard let budget, let accounts else { return AccountsModel(netWorth: summary?.long("netWorth"), sections: []) }
        return AccountsModel(netWorth: summary?.long("netWorth"), sections: accountSections(budget: budget, summary: summary, needs: needs, accounts: accounts))
    }

    /// On the spot, only once the set and the accounts have been read for this snapshot: else the load reads them.
    @MainActor static func instant(_ store: BudgetStore) -> AccountsModel? {
        guard let needs = NeedsCategoryKeep.counts(NeedsCategoryKeep.key(store)), let accounts = AccountsKeep.shared.current(store) else { return nil }
        return make(budget: store.budget, summary: store.summary, needs: needs, accounts: accounts)
    }

    @MainActor static func load(_ store: BudgetStore) async -> AccountsModel {
        let budget = store.budget, summary = store.summary
        async let needs = NeedsCategoryKeep.load(store)
        async let accounts = AccountsKeep.shared.load(store)
        let (counts, read) = await (needs, accounts)
        return await Task.detached(priority: .userInitiated) { make(budget: budget, summary: summary, needs: counts, accounts: read) }.value
    }
}

extension PageWarm {
    /// Accounts, made while another tab is open, so the tab opens on its balances.
    static func accounts(_ store: BudgetStore) -> Page? {
        Page(name: AccountsView.page, scope: "", version: store.pageVersion) { await AccountsModel.load(store) }
    }
}

private enum AccountsPage: Hashable { case netWorth }

/// What the account form opens with: an account to edit, or nil for a new one.
struct AccountFormRequest: Identifiable {
    let id = UUID()
    var account: JSON?
    /// The type the account to edit opens on, the engine's (`AccountsRead.Account.editingType`):
    /// an imported tracked card opens as a tracking type, so saving never changes its kind.
    var editingType: String?
    /// The kind a new account starts as: a loan, from the Loan planner.
    var type: String?
    /// Opened by the guide (the first month's Add an account): the form's tour starts by itself
    /// the first time.
    var guided = false
}

/// Folded sections, remembered while the app runs per budget, as Android and the desktop keep them.
@MainActor private enum AccountSectionMemory {
    static var folded: [String: Set<String>] = [:]
    static func get(_ budget: String?) -> Set<String> { budget.flatMap { folded[$0] } ?? ["closed"] }
}

/// Accounts: cash, credit, tracking and closed accounts, each kind a section with its total.
/// A tap opens the account's transactions; a long press, its actions.
struct AccountsView: View {
    @Environment(BudgetStore.self) private var store
    @Environment(SyncCoordinator.self) private var sync
    @State private var folded: Set<String> = AccountSectionMemory.get(nil)
    @State private var form: AccountFormRequest?
    @State private var reconciling: JSON?
    @State private var paying: String?
    @State private var loanFor: String?
    /// Brief 01: a close or reopen that touches more than the account, said first.
    @State private var closing: Closing?
    private struct Closing: Identifiable { let id = UUID(); var line: AccountLine; var archived: Bool; var lines: [String] }
    @State private var addShrink = AddButtonShrink()
    @State private var launchPage: AccountsLaunch?

    /// The page as last worked out: kept between visits and made ahead, so the tab opens on it.
    @State private var model = Loaded<AccountsModel>()

    static let page = "accounts"

    /// Debug builds open the first account's register (`-open register`) or net worth (`-open networth`) at launch.
    private enum AccountsLaunch: Hashable { case register(String), netWorth }

    var body: some View {
        NavigationStack {
            withSheets
                // Folds kept per budget while the app runs: the page made again (a wider window, a budget
                // opened and back) shows them as they were left.
                .onChange(of: store.budgetKey, initial: true) { _, key in folded = AccountSectionMemory.get(key) }
                .onChange(of: folded) { _, folds in if let key = store.budgetKey { AccountSectionMemory.folded[key] = folds } }
        }
    }

    /// The page with the sheets and the question it opens. `body`, `withSheets`, `decorated` and
    /// `list` are kept apart so the compiler checks shorter chains (a long one times out on older Xcodes).
    private var withSheets: some View {
        decorated
            .overlay(alignment: .bottomTrailing) { AddTransactionButton(shrink: addShrink) }
            .startPaneContent()
            .sheet(item: $form) { AccountForm(request: $0) }
            .impactQuestion($closing, title: { closingTitle($0) }, lines: \.lines,
                            action: { $0.archived ? String(localized: "Close account") : String(localized: "Reopen account") },
                            confirm: { setClosed($0.line, $0.archived) }, dismissed: { closing = nil })
            .sheet(item: Binding(get: { paying.map { IdentifiedText(value: $0) } }, set: { paying = $0?.value })) { CardPaymentSheet(accountId: $0.value) }
            .sheet(item: Binding(get: { loanFor.map { IdentifiedText(value: $0) } }, set: { loanFor = $0?.value })) { loan in LoanEditor(accountId: loan.value, terms: store.budget?.rows("loans").first { $0.text("accountId") == loan.value }) }
            .sheet(item: Binding(get: { reconciling.map { IdentifiedJSON(value: $0) } }, set: { reconciling = $0?.value })) { ReconcileSheet(account: $0.value) }
    }

    /// The list with its bar and the pages it opens.
    private var decorated: some View {
        list
            .groupedList()
            .tightTop()
            .readableWidth()
            .pageProgress(model)
            // Worked out on the spot only when nothing at all was kept or made ahead and the
            // Needs-a-category set is already read for this snapshot (Budget reads it too).
            .loadPage(Self.page, version: store.pageVersion, into: $model,
                      instant: { AccountsModel.instant(store) }) { await AccountsModel.load(store) }
            .shrinksAddButton(addShrink)
            .refreshable {
                store.foreground(force: true)
                await sync.syncAutomatically()
            }
            .barTitle(Text("Accounts"))
            .toolbar {
                ToolbarItem(placement: .trailingBar) {
                    if !store.viewOnly {
                        Button { if store.requireEditAccess() { form = AccountFormRequest() } } label: { Image(systemName: "plus") }
                            .accessibilityLabel("Add account").guideTarget(GuideStop(page: "accounts", id: "add"))
                    }
                }
                ToolbarItem(placement: .trailingBar) { GuidePageHelpButton(page: "accounts") }
                ToolbarItem(placement: .trailingBar) { AssistantBarButton(page: "accounts") }
                ToolbarItem(placement: .trailingBar) { BudgetActionsMenu() }
            }
            .searchResults(.accounts)
            .navigationDestination(for: RegisterTarget.self) { TransactionsList(target: $0) }
            .navigationDestination(for: AccountsPage.self) { _ in StandaloneReport(id: "networth") }
            .startsGuideTour("accounts")
            .navigationDestination(item: $launchPage) { page in
                switch page {
                case .register(let id): TransactionsList(target: RegisterTarget(account: id, search: LaunchRoute.registerSearch ?? ""))
                case .netWorth: StandaloneReport(id: "networth")
                }
            }
            .task {
                guard LaunchRoute.open != nil else { return }
                var sections = model.value?.sections ?? []
                if model.value == nil { sections = await AccountsModel.load(store).sections }
                switch LaunchRoute.open {
                case "register": launchPage = (sections.first?.lines.first?.id).map { .register($0) }
                case "networth": launchPage = .netWorth
                case "loanRegister": launchPage = (store.budget?.rows("accounts").first { $0.text("kind") == "tracking" && $0.text("name").localizedCaseInsensitiveContains("loan") }?.text("id")).map { .register($0) }
                case "cardRegister": launchPage = (store.budget?.rows("accounts").first { $0.text("kind") == "credit" }?.text("id")).map { .register($0) }
                case "addAccount": if store.requireEditAccess() { form = AccountFormRequest() }
                case "editAccount": form = sections.first?.lines.first.map { AccountFormRequest(account: $0.account, editingType: $0.editingType) }
                case "reconcile": reconciling = sections.first?.lines.first?.account
                case "pay": paying = store.budget?.rows("accounts").first { $0.text("kind") == "credit" }?.text("id")
                case "loanDetails": loanFor = store.budget?.rows("accounts").first { $0.text("kind") == "tracking" }?.text("id")
                case let route? where route.hasPrefix("register:"): launchPage = .register(String(route.dropFirst("register:".count)))
                default: return
                }
                LaunchRoute.open = nil
            }
    }

    /// Net worth, then a section for each kind of account.
    @ViewBuilder private var list: some View {
        let currency = store.currency
        let sections = model.value?.sections ?? []
        AppList {
            if let netWorth = model.value?.netWorth {
                Section {
                    // Opens the Net worth report, month by month.
                    NavigationLink(value: AccountsPage.netWorth) {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text("Net Worth").font(.subheadline).foregroundStyle(Color.secondary)
                                Text(amounts: money(netWorth, currency))
                                    .font(.system(.title, weight: .heavy)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.6)
                                    .foregroundStyle(netWorth < 0 ? Color.urNegative : .primary)
                                    // A change from an edit or sync rolls in, as Unassigned does on Budget.
                                    .contentTransition(.numericText(value: Double(netWorth)))
                            }
                            Spacer()
                            Image(systemName: "chart.line.uptrend.xyaxis").font(.title2).foregroundStyle(Color.urAccent)
                        }
                        .padding(.vertical, 4)
                    }
                    .accessibilityHint("Shows net worth month by month")
                }
            }
            if sections.isEmpty && model.value != nil {
                EmptyState(title: String(localized: "Add your first account"),
                           detail: String(localized: "Start with your checking or spending account and its current balance."),
                           symbol: "building.columns", action: String(localized: "Add account")) { form = AccountFormRequest() }
            }
            let first = sections.first { !folded.contains($0.id) && !$0.lines.isEmpty }?.lines.first?.id
            ForEach(sections) { section in
                accountSection(section, first: first, currency: currency)
            }
            Color.clear.frame(height: AddTransactionButton.listClearance).listRowBackground(Color.clear)
        }
    }

    /// A kind's section: its header, and its accounts while it's open. `first` is the account the
    /// tour points at.
    private func accountSection(_ section: AccountSection, first: String?, currency: String) -> some View {
        let open = !folded.contains(section.id)
        return Section {
            if open {
                ForEach(section.lines) { line in
                    accountLink(line, section, tour: line.id == first)
                }
                .compactRows()
            }
        } header: {
            sectionHeader(section, open: open, currency: currency)
        }
        .heldStill(model.held)
    }

    /// An account's row: a tap opens its transactions, a long press its actions.
    private func accountLink(_ line: AccountLine, _ section: AccountSection, tour: Bool) -> some View {
        let stop: GuideStop? = tour ? GuideStop(page: "accounts", id: "list") : nil
        return NavigationLink(value: RegisterTarget(account: line.id)) { row(line) }
            .contextMenu { menu(line, section) }
            .guideTarget(stop)
    }

    /// A kind's header: its name and total, folding its accounts away on a tap.
    private func sectionHeader(_ section: AccountSection, open: Bool, currency: String) -> some View {
        let total = section.total.map { money($0, currency) } ?? "—"
        return Button {
            withAnimation { if open { folded.insert(section.id) } else { folded.remove(section.id) } }
        } label: {
            HStack {
                // Points to where the text goes (left in Arabic), and down once open.
                Image(systemName: "chevron.right").font(.caption.weight(.bold)).rotationEffect(.degrees(open ? 90 : 0))
                    .flipsForRightToLeftLayoutDirection(true).foregroundStyle(Color.secondary)
                Text(section.name).font(.title3.bold())
                Spacer()
                Text(amounts: total).monospacedDigit().lineLimit(1)
                    .foregroundStyle(section.id != "closed" && (section.total ?? 0) < 0 ? Color.urNegative : .primary)
            }
            .font(.headline)
            .foregroundStyle(Color.primary)
            .textCase(nil)
        }
        .buttonStyle(.plain)
        // A hidden total is read "Amount hidden" (AmountPrivacy).
        .accessibilityLabel(open ? "\(section.name), \(AmountPrivacy.spoken(total)). Collapse" : "\(section.name), \(AmountPrivacy.spoken(total)). Expand")
    }

    private func row(_ line: AccountLine) -> some View {
        HStack(spacing: 10) {
            AccountIcon(account: line.account)
            VStack(alignment: .leading, spacing: 2) {
                // One line where it fits, a point smaller before it takes a second.
                ViewThatFits(in: .horizontal) {
                    Text(line.name).font(.body.weight(.medium)).lineLimit(1)
                    Text(line.name).font(.callout.weight(.medium)).lineLimit(1)
                    Text(line.name).font(.body.weight(.medium)).lineLimit(2)
                }
                .foregroundStyle(line.inNetWorth ? .primary : .secondary)
                // "Checking" under an account called Checking says nothing new.
                if line.subtitle.caseInsensitiveCompare(line.name) != .orderedSame {
                    Text(line.subtitle).font(.footnote).foregroundStyle(Color.secondary).lineLimit(1)
                }
            }
            Spacer(minLength: 4)
            if line.needsCategory > 0 {
                Circle().fill(Color.urAttention).frame(width: 9, height: 9).accessibilityLabel("Needs a category")
            }
            if line.approvals > 0 {
                Text(line.approvals > 99 ? "99+" : "\(line.approvals)")
                    .font(.caption.bold()).foregroundStyle(.white)
                    .padding(.horizontal, 6).frame(minWidth: 20, minHeight: 20)
                    .background(Color.urAccent, in: Capsule())
                    .accessibilityLabel("\(line.approvals) to approve")
            }
            // The balance is never broken over two lines; a long name gives way to it.
            Text(amounts: line.balanceText).font(.body.weight(.semibold)).monospacedDigit().lineLimit(1).fixedSize().layoutPriority(1)
                .foregroundStyle(!line.inNetWorth ? .secondary : line.balance < 0 ? Color.urNegative : .primary)
                .contentTransition(.numericText())
        }
    }

    @ViewBuilder private func menu(_ line: AccountLine, _ section: AccountSection) -> some View {
        Button { form = AccountFormRequest(account: line.account, editingType: line.editingType) } label: { Label("Edit account", systemImage: "pencil") }
        Button { reconciling = line.account } label: { Label("Reconcile", systemImage: "lock") }.disabled(line.archived)
        // Only an open card in the budget with its payment category takes a payment here.
        if line.card {
            Button { paying = line.id } label: { Label("Make a payment", systemImage: "creditcard") }
        }
        if line.loan {
            Button { loanFor = line.id } label: { Label("Loan details & payoff", systemImage: "percent") }
        }
        Divider()
        let index = section.lines.firstIndex { $0.id == line.id } ?? 0
        Button { move(line, section, -1) } label: { Label("Move up", systemImage: "arrow.up") }.disabled(index == 0)
        Button { move(line, section, 1) } label: { Label("Move down", systemImage: "arrow.down") }.disabled(index == section.lines.count - 1)
        Divider()
        Button {
            let archived = !line.archived
            // What else it touches (schedules, loan details) is said first (brief 01); else it's at once.
            Task {
                let lines = await store.accountImpact(["id": .string(line.id), "archived": .bool(archived)])
                if lines.isEmpty { setClosed(line, archived) } else { closing = Closing(line: line, archived: archived, lines: lines) }
            }
        } label: {
            Label(line.archived ? "Reopen account" : "Close account", systemImage: line.archived ? "tray.and.arrow.up" : "archivebox")
        }
    }

    /// One engine edit (accounts.rs update); Undo takes it back.
    private func setClosed(_ line: AccountLine, _ archived: Bool) {
        store.runCommand("accountUpdate", ["id": .string(line.id), "archived": .bool(archived)]) {
            store.showToast(closingMessage(line, archived: archived), undo: true)
        }
    }

    private func closingTitle(_ closing: Closing) -> String {
        let name = closing.line.name
        return closing.archived ? String(localized: "Close \(name)?") : String(localized: "Reopen \(name)?")
    }

    /// "Closed Visa." (with the balance it still has, if any) or "Reopened Visa."
    private func closingMessage(_ line: AccountLine, archived: Bool) -> String {
        guard archived else { return String(localized: "Reopened \(line.name).") }
        guard line.balance != 0 else { return String(localized: "Closed \(line.name).") }
        return String(localized: "Closed \(line.name). It still has a balance of \(line.balanceText).")
    }

    private func move(_ line: AccountLine, _ section: AccountSection, _ delta: Int) {
        guard let index = section.lines.firstIndex(where: { $0.id == line.id }), section.lines.indices.contains(index + delta) else { return }
        let neighbour = section.lines[index + delta].id
        // Only the section's own places change, and only from the order shown: the engine leaves a
        // section whose order changed since as it is (accounts.rs `move_account`).
        store.workflow(["type": "moveAccount", "id": .string(line.id), "neighbour": .string(neighbour), "after": .bool(delta > 0),
                        "shown": .array(section.lines.map { .string($0.id) })])
    }
}

extension View {
    /// What a close, reopen or type change touches beyond the account, asked before it's made
    /// (brief 01): `item`'s question, its lines, and one action beside Cancel. `dismissed` runs
    /// when it goes away without the action.
    fileprivate func impactQuestion<Item: Identifiable>(_ item: Binding<Item?>, title: @escaping (Item) -> String, lines: @escaping (Item) -> [String],
                                                        action: @escaping (Item) -> String, confirm: @escaping (Item) -> Void,
                                                        dismissed: @escaping () -> Void) -> some View {
        modifier(ImpactQuestionModifier(item: item, title: title, lines: lines, action: action, confirm: confirm, dismissed: dismissed))
    }
}

/// The question as a confirmation dialog; but where that would be a popover (a regular width, an
/// iPad's) at accessibility sizes, a sheet: the popover is too short there for the question, and
/// cut its only action at its foot ("Close / account", A6-F6), so the words scroll above the action
/// pinned at the sheet's foot. A phone's action sheet scrolls its words with its actions in view.
private struct ImpactQuestionModifier<Item: Identifiable>: ViewModifier {
    @Binding var item: Item?
    var title: (Item) -> String
    var lines: (Item) -> [String]
    var action: (Item) -> String
    var confirm: (Item) -> Void
    var dismissed: () -> Void
    @Environment(\.dynamicTypeSize) private var typeSize
    @Environment(\.horizontalSizeClass) private var widthClass

    func body(content: Content) -> some View {
        let asSheet = typeSize.isAccessibilitySize && widthClass == .regular
        content
            .confirmationDialog(item.map(title) ?? "", isPresented: Binding(get: { item != nil && !asSheet }, set: { if !$0 { dismissed() } }),
                                titleVisibility: .visible, presenting: item) { asked in
                Button(action(asked)) { confirm(asked) }
                Button("Cancel", role: .cancel) {}
            } message: { asked in
                Text(lines(asked).joined(separator: "\n"))
            }
            .sheet(item: Binding(get: { asSheet ? item : nil }, set: { if $0 == nil { dismissed() } })) { asked in
                ImpactQuestionSheet(title: title(asked), message: lines(asked).joined(separator: "\n"), action: action(asked)) { confirm(asked) }
            }
    }
}

/// The question on a sheet of its own: its title and lines scroll, Cancel is on the bar and the
/// action is pinned across the foot, as Quick assign's Apply is, so it always shows.
private struct ImpactQuestionSheet: View {
    var title: String
    var message: String
    var action: String
    var confirm: () -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    Text(title).font(.title2.bold()).accessibilityAddTraits(.isHeader)
                    Text(message).foregroundStyle(Color.secondary)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding()
            }
            .background(Color.groupedBackground)
            .inlineTitle()
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
            .safeAreaInset(edge: .bottom) {
                Button {
                    confirm()
                    dismiss()
                } label: {
                    Text(action).fontWeight(.semibold).frame(maxWidth: .infinity, minHeight: 34)
                }
                .buttonStyle(.borderedProminent)
                .padding()
                .background(.bar)
            }
        }
    }
}

/// Adding or editing an account: its name, type, balance, a card's credit limit, note and whether it counts in net worth.
struct AccountForm: View {
    @Environment(BudgetStore.self) private var store
    var request: AccountFormRequest
    @State private var name: String
    @State private var type: String
    /// The type the form opened on: left so, an edit leaves the saved type as it is.
    @State private var startType: String
    /// Empty for a new account (the field shows 0.00), so typing doesn't start by deleting it.
    @State private var balance: String
    /// A new debt's balance is typed as its size: owed (the default) or a positive balance.
    @State private var mode = "owed"
    /// A credit account's limit; empty for none.
    @State private var creditLimit: String
    @State private var note: String
    @State private var archived: Bool
    @State private var includeCD = false
    @State private var netWorth: Bool
    /// A new loan's rate, payment and fees; one that's there has them on its own page.
    @State private var loan = LoanDraft()
    /// F05 (brief 01): changes to its reconciled entries are reviewed first.
    @State private var protect: Bool
    /// A close, reopen or type change that touches more than the account, said before it's saved.
    @State private var impact: ImpactQuestion?
    private struct ImpactQuestion: Identifiable { let id = UUID(); var title: String; var lines: [String]; var answer: Once }
    /// Answers the question once, however the dialog goes away.
    @MainActor private final class Once {
        private var continuation: CheckedContinuation<Bool, Never>?
        init(_ continuation: CheckedContinuation<Bool, Never>) { self.continuation = continuation }
        func resume(_ go: Bool) { continuation?.resume(returning: go); continuation = nil }
        // The form gone with the question still up (the sheet closed from elsewhere): nothing is saved.
        deinit { continuation?.resume(returning: false) }
    }
    @State private var loaded = false
    /// What each field is for, from the ? or by itself the first time the guide opens the form.
    @State private var tour = GuideFormTour("account")
    @State private var edits = FormEdits()

    /// The form starts on the account as it is, so the sheet is laid out once as it rises: filled
    /// in once it was up, it was laid out empty first and then again.
    init(request: AccountFormRequest) {
        self.request = request
        let original = request.account
        _name = State(initialValue: original?.text("name") ?? "")
        // An untyped account opens on the engine's reading of it, as the accounts list shows it: an
        // imported debt stays a debt.
        let startType = original.map { request.editingType ?? $0.text("accountType") } ?? request.type ?? "checking"
        _startType = State(initialValue: startType)
        _type = State(initialValue: startType)
        _balance = State(initialValue: original.map { Money.editable($0.long("openingBalance")) } ?? "")
        _creditLimit = State(initialValue: original.flatMap { AccountTypes.creditLimit($0) }.map { Money.editable($0) } ?? "")
        _note = State(initialValue: original?.text("note") ?? "")
        _archived = State(initialValue: original?.flag("archived") ?? false)
        _netWorth = State(initialValue: original.map { AccountTypes.inNetWorth($0) } ?? true)
        _protect = State(initialValue: original?.flag("confirmReconciledChanges") ?? false)
    }

    /// Starts the form's tour; by itself, once the sheet is up and settled.
    private func startTour(auto: Bool = false) {
        let tracking = AccountsKeep.shared.types[type]?.kind == "tracking"
        tour.start(after: .milliseconds(auto ? 700 : 350)) { Guide.accountStops(tracking: tracking) }
    }

    var body: some View {
        let original = request.account
        // Each type's kind and whether it's owed, the engine's (`AccountsRead.types`).
        let rules = AccountsKeep.shared.types
        let kind = rules[type]?.kind ?? ""
        let liability = rules[type]?.liability ?? false
        let existingKind = original?.text("kind")
        // An account keeps its kind: only the types of it are offered (just its own until the rules are read).
        let choices = AccountTypes.all.filter { store.supportsDeposits || $0.id != "termDeposit" }.filter { existingKind == nil || existingKind == "" || (rules.isEmpty ? $0.id == type : rules[$0.id]?.kind == existingKind) }
        FormSheet(title: original == nil ? String(localized: "Add account") : String(localized: "Edit account"),
                  confirm: original == nil ? String(localized: "Add") : String(localized: "Save"),
                  enabled: !name.trimmingCharacters(in: .whitespaces).isEmpty, edits: edits) {
            let typed = balance.trimmingCharacters(in: .whitespaces).isEmpty ? 0 : try Money.parse(balance)
            let sized = original == nil && liability
            // Only tracking accounts can stay out of net worth.
            let counted = kind != "tracking" || netWorth
            // Only credit accounts have a limit; blank means none.
            let credit = kind == "credit"
            let limit = try credit ? AccountTypes.parseCreditLimit(creditLimit) : nil
            let trimmed = name.trimmingCharacters(in: .whitespaces)
            // One engine change (accounts.rs): the account with a card's payment category (renamed with it,
            // by id) and a cleared limit taken away. Fields this form doesn't show are kept.
            if let original {
                var change: JSON = ["id": .string(original.text("id"))]
                if trimmed != original.text("name") { change["name"] = .string(trimmed) }
                // A type left as the form found it stays as saved: renaming an imported tracked card never makes it a debt.
                if type != startType { change["accountType"] = .string(type) }
                if note != original.text("note") { change["note"] = .string(note) }
                if typed != original.long("openingBalance") { change["openingBalance"] = .int(typed) }
                if archived != original.flag("archived") { change["archived"] = .bool(archived) }
                if counted != AccountTypes.inNetWorth(original) { change["netWorth"] = .bool(counted) }
                if credit && limit != AccountTypes.creditLimit(original) { change["creditLimit"] = limit.map { .int($0) } ?? .null }
                // What a close, reopen or type change touches beyond the account is said first.
                let lines = await store.accountImpact(change)
                if !lines.isEmpty {
                    let title = archived != original.flag("archived")
                        ? (archived ? String(localized: "Close \(original.text("name"))?") : String(localized: "Reopen \(original.text("name"))?"))
                        : String(localized: "Change the type of \(original.text("name"))?")
                    let go = await withCheckedContinuation { impact = ImpactQuestion(title: title, lines: lines, answer: Once($0)) }
                    if !go { throw ReviewDeclined(answer: .later) }
                }
                // F05: asking before its reconciled entries change, in the same change.
                var steps: [(String, JSON)] = change.object.count > 1 ? [("accountUpdate", change)] : []
                if protect != original.flag("confirmReconciledChanges") {
                    steps.append(("workflow", ["action": ["type": "setReconciledProtection", "accountId": .string(original.text("id")), "enabled": .bool(protect)]]))
                }
                try await store.committing(steps, original: ("accounts", original))
            } else {
                // The balance as typed, with what it means: the engine signs it, once.
                var account: JSON = ["id": .string(UUID().uuidString.lowercased()), "name": .string(trimmed), "accountType": .string(type),
                                     "balance": .int(sized ? Int64(clamping: typed.magnitude) : typed), "balanceMode": .string(sized ? mode : "signed"),
                                     "note": .string(note), "netWorth": .bool(counted)]
                if type == "termDeposit" { account["onBudget"] = .bool(includeCD) }
                if let limit { account["creditLimit"] = .int(limit) }
                // The loan's details in the same change, after the account they're of.
                var steps: [(String, JSON)] = [("accountCreate", account)]
                if rules[type]?.loan == true, let terms = try loan.newTerms(accountId: account.text("id")) {
                    steps.append(("loanSavePlan", ["accountId": account["id"], "terms": terms]))
                }
                try await store.committing(steps)
                store.showToast(String(localized: "Added \(trimmed)."))
            }
        } content: {
            Section {
                TextField("Account name", text: $name).wordsCapitalized()
                Picker("Account type", selection: $type) {
                    ForEach(choices, id: \.id) { Text($0.label).tag($0.id) }
                }
                .guideField("type")
            } footer: {
                if type == "termDeposit" {
                    Text("On-budget deposits can fund categories. The balance stays locked until the bank releases it.")
                } else {
                    Text(kind == "cash" ? "Its money is in your budget, ready to assign." : kind == "credit" ? "A category is made for it, to hold the money set aside for the card." : "Tracked outside the budget, in net worth.")
                }
            }
            Section {
                AmountField(title: balanceTitle(new: original == nil), text: $balance)
                    .guideField("balance")
                    // A new debt's size: a pasted minus means owed, and goes.
                    .onChange(of: balance) { _, value in
                        let trimmed = value.trimmingCharacters(in: .whitespaces)
                        guard original == nil, liability, let first = trimmed.first, first == "-" || first == "−" else { return }
                        mode = "owed"
                        balance = String(trimmed.dropFirst()).trimmingCharacters(in: .whitespaces)
                    }
                if original == nil && liability {
                    Picker("Balance", selection: $mode) {
                        Text("Money owed").tag("owed")
                        Text("Positive balance").tag("positive")
                    }
                    .pickerStyle(.segmented)
                    if let preview = openingPreview {
                        Text(amounts: String(localized: "Starts at \(money(preview, store.currency))")).font(.footnote).monospacedDigit()
                            .foregroundStyle(preview < 0 ? Color.urNegative : .secondary)
                    }
                }
            } footer: {
                // No footer at all when there's nothing to say: an empty one leaves a gap.
                let footer = balanceFooter(new: original == nil, liability: liability)
                if !footer.isEmpty { Text(footer) }
            }
            if kind == "credit" {
                Section {
                    AmountField(title: String(localized: "Credit limit (\(store.currency))"), text: $creditLimit)
                } footer: {
                    Text("Optional. Shows how much credit you have left.")
                }
            }
            if original == nil, rules[type]?.loan == true {
                Section {
                    LoanTermsFields(draft: $loan, mortgage: type == "mortgage")
                    NavigationLink { LoanCategoryPage(category: $loan.category) } label: { LoanCategoryRow(category: loan.category) }
                } header: {
                    Text("Loan details")
                } footer: {
                    Text(type == "mortgage" ? "The payment includes the escrow. The month's interest and escrow are added to the loan with its first payment each month. Leave the payment blank for no loan details."
                         : "The payment includes the fees. The month's interest and fees are added to the loan with its first payment each month. Leave the payment blank for no loan details.")
                }
            }
            Section {
                TextField("Note", text: $note, axis: .vertical).lineLimit(2...6)
            }
            if kind == "tracking" || original != nil {
                Section {
                    if kind == "tracking" {
                        if type == "termDeposit", original == nil {
                            Toggle("Include term deposit in budget", isOn: $includeCD)
                        }
                        Toggle("Count in net worth", isOn: $netWorth)
                            .guideField("netWorth")
                    }
                    if original != nil {
                        Toggle("Account closed", isOn: $archived)
                    }
                } footer: {
                    Text(original != nil ? "A closed account keeps its history and balance in the budget." : "")
                }
            }
            if store.supportsPlans && original != nil {
                Section {
                    Toggle("Ask before reconciled entries change", isOn: $protect)
                } footer: {
                    // Older apps keep the setting but don't ask (plan 8.2).
                    let help = [String(localized: "Changing, deleting or undoing a reconciled entry in this account first shows what changes, with the balance and cleared balance before and after."),
                                String(localized: "Older UrBudget apps don't ask first.")]
                    Text(help.joined(separator: " "))
                }
            }
        } help: {
            startTour()
        }
        .impactQuestion($impact, title: \.title, lines: \.lines, action: { _ in String(localized: "Save") },
                        confirm: { asked in impact = nil; asked.answer.resume(true) },
                        dismissed: { if let asked = impact { impact = nil; asked.answer.resume(false) } })
        // The tour is the form's, drawn over it and its bar inside the sheet.
        .environment(tour)
        .overlay { GuideFormTourLayer(tour: tour) }
        .onDisappear { tour.end() }
        .retainingEditorDraft("account", values: draft)
        .notingEdits(edits, typed)
        .onAppear {
            guard !loaded else { return }
            loaded = true
            if Guide.formTourStartsItself("account", guided: request.guided, practice: GuidePractice.isPractice(store.budget)) {
                startTour(auto: true)
            }
        }
        // The types' rules, read once with the budget's accounts if no page has read them yet. An
        // account opened before they were read opens on the engine's reading of its type then.
        .task {
            let read = await AccountsKeep.shared.load(store)
            guard let id = request.account?.text("id"), request.editingType == nil, type == startType,
                  let editing = read?.account(id)?.editingType, editing != type else { return }
            startType = editing
            type = editing
        }
    }

    private var draft: JSON {
        ["name": .string(name), "type": .string(type), "balance": .string(balance), "creditLimit": .string(creditLimit),
         "note": .string(note), "archived": .bool(archived), "netWorth": .bool(netWorth),
         "loan": ["rate": .string(loan.rate), "payment": .string(loan.payment), "fees": .string(loan.fees), "category": .string(loan.category)]]
    }

    /// What the person has put in it: the type an untyped account turns out to have isn't theirs.
    private var typed: JSON {
        var typed = draft
        if type == startType { typed["type"] = .null }
        typed["mode"] = .string(mode)
        typed["includeCD"] = .bool(includeCD)
        typed["protect"] = .bool(protect)
        return typed
    }

    /// A new debt's balance as the engine will start it: owed below zero, a positive balance above.
    private var openingPreview: Int64? {
        let typed = balance.trimmingCharacters(in: .whitespaces).isEmpty ? 0 : (try? Money.parse(balance))
        return typed.map { Int64(clamping: $0.magnitude) * (mode == "owed" ? -1 : 1) }
    }

    private func balanceTitle(new: Bool) -> String {
        let currency = store.currency
        return new ? String(localized: "Current balance (\(currency))") : String(localized: "Opening balance (\(currency))")
    }

    /// How to enter a debt, and for an existing account what changing its balance or kind means.
    private func balanceFooter(new: Bool, liability: Bool) -> String {
        // A new debt's balance says itself whether it's owed (the picker above), so it needs no sign.
        let debt: String? = liability
            ? new ? nil : String(localized: "Enter what you owe as a negative amount.")
            : new ? String(localized: "For debt, enter a negative balance.") : nil
        let history: String? = new ? nil : String(localized: "Changing an opening balance changes the account’s entire history.")
        let kinds: String? = new ? nil
            : String(localized: "To switch between cash, credit and tracking, create a new account so past transactions keep their budget treatment.")
        return [debt, history, kinds].compactMap { $0 }.joined(separator: " ")
    }
}

/// Reconciling, as YNAB asks it: is the cleared balance what the bank says? If not, enter the bank's.
struct ReconcileSheet: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var account: JSON
    @State private var differs = false
    @State private var balance = ""
    @State private var date = Dates.today
    @State private var preview: Int64?
    @State private var loading = false
    /// The check has taken a moment: only then does its spinner show.
    @State private var slow = false
    @State private var error: String?
    @State private var adjustmentId = UUID().uuidString.lowercased()
    @State private var edits = FormEdits()

    var body: some View {
        let currency = store.currency
        let total = store.summary?.rows("accounts").first { $0.text("id") == account.text("id") }
        let cleared: Int64 = {
            if let total, case .int(let today) = total["clearedThroughToday"] { return today }
            return total?.long("cleared") ?? 0
        }()
        NavigationStack {
            CompactForm {
                Section {
                    VStack(spacing: 4) {
                        // The account's whole name, which the bar between its two buttons would cut short.
                        Text(account.text("name")).font(.headline).multilineTextAlignment(.center).padding(.bottom, 6)
                        Text("Is your cleared balance").foregroundStyle(Color.secondary)
                        Text(amounts: money(cleared, currency)).font(.system(size: 32, weight: .heavy)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.6)
                        Text("what your bank shows?").foregroundStyle(Color.secondary)
                    }
                    .frame(maxWidth: .infinity)
                    .listRowBackground(Color.clear)
                }
                if !differs && preview == nil {
                    Section {
                        HStack(spacing: 12) {
                            Button { withAnimation(.snappy) { differs = true } } label: { Text("No").frame(maxWidth: .infinity) }.buttonStyle(.bordered).tint(Color.primary)
                            Button {
                                balance = Money.editable(cleared)
                                review()
                            } label: { Text("Yes").frame(maxWidth: .infinity) }
                            .buttonStyle(.borderedProminent).tint(.urPositive)
                            .disabled(total == nil || loading)
                        }
                        .listRowBackground(Color.clear)
                        .listRowInsets(EdgeInsets())
                    }
                }
                if differs {
                    Section {
                        AmountField(title: String(localized: "Bank's balance"), text: $balance).onChange(of: balance) { preview = nil }
                        DayPicker(title: String(localized: "Statement date"), iso: $date).onChange(of: date) { preview = nil }
                    } footer: {
                        Text("Mark the transactions on your statement as cleared first; any difference left becomes an adjustment.")
                    }
                }
                if loading && slow { ProgressRow() }
                if let preview {
                    if preview == 0 {
                        Notice(text: String(localized: "Balances match. Cleared transactions will be locked as reconciled."), tone: "positive", icon: "lock.fill")
                    } else {
                        Notice(text: String(localized: "An adjustment of \(money(preview, currency)) will be recorded. Look for missing or incorrect transactions first."),
                               tone: "attention", icon: "exclamationmark.triangle.fill")
                    }
                }
                if let error { FormErrorView(message: error) }
            }
            .navigationTitle("Reconcile")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { CancelButton(edits: edits) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button(preview == nil ? "Review" : preview == 0 ? "Reconcile" : "Adjust & finish") {
                        if preview == nil { review() } else { finish() }
                    }
                    .fontWeight(.semibold)
                    .disabled(total == nil || loading || !(differs || preview != nil))
                }
            }
        }
        .whenSlow(loading, $slow)
        .retainingEditorDraft("reconcile", values: ["account": account, "balance": .string(balance), "date": .string(date), "differs": .bool(differs)])
        // Yes and No are answers, not something typed: the bank's own figure is.
        .notingEdits(edits, differs ? ["balance": .string(balance), "date": .string(date)] : ["balance": "", "date": .string(date)])
        .asksBeforeDiscarding(edits)
        .sheetDetents([.medium, .large])
    }

    private func params() throws -> JSON {
        ["accountId": .string(account.text("id")), "balance": .int(try Money.parse(balance)), "date": .string(date), "adjustmentId": .string(adjustmentId)]
    }

    private func review() {
        attempt($error) {
            let params = try params()
            let version = store.version
            loading = true
            Task {
                defer { loading = false }
                do {
                    let candidate = try await store.query("reconcile", params)
                    // Only for what Finish would now do: a balance or date changed since, or a
                    // budget that has, is reviewed again.
                    guard (try? self.params()) == params, version == store.version else { return }
                    // What it would do takes the place of Yes and No, rather than swapping in a frame.
                    withAnimation(.snappy) { preview = candidate.row("transactions", id: adjustmentId)?.long("amount") ?? 0 }
                } catch {
                    self.error = error.localizedDescription
                }
            }
        }
    }

    private func finish() {
        attempt($error) {
            store.runCommand("reconcile", try params(), then: { dismiss() })
        }
    }
}
