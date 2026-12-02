import SwiftUI
import UniformTypeIdentifiers

/// One transaction as the register draws it: everything formatted once, off the main thread.
private struct TransactionLine: Identifiable, Sendable {
    struct Chip: Sendable, Hashable { var text: String; var attention: Bool; var positive = false }
    var id: String
    var date: String
    var payee: String
    var transfer: Bool
    var card: Bool
    var otherAccount: String
    var amount: Int64
    var amountText: String
    var chips: [Chip]
    var accountName: String
    var memo: String
    var cleared: String
    var future: Bool
    var flag: String
    var approved: Bool
    /// Spending that can be paid back (Reimburse in its menu).
    var reimbursable = false
}

private struct DaySection: Identifiable, Sendable {
    var id: String
    var label: String
    var lines: [TransactionLine]
}

/// Formats the entries as the register draws them, as one account's register sees them.
private func registerLines(_ entries: [RegisterIndex.Entry], account: String, budget: JSON, today: String) -> [TransactionLine] {
    let currency = budget.text("currency")
    var accounts: [String: JSON] = [:]
    for a in budget.rows("accounts") { accounts[a.text("id")] = a }
    var categories: [String: String] = [:]
    for c in budget.rows("categories") { categories[c.text("id")] = c.text("name") }
    let uncategorized = Uncategorized(budget: budget, today: today)
    func splitName(_ t: JSON, _ part: JSON) -> String {
        if !part.text("transferAccountId").isEmpty { return String(localized: "Transfer") }
        if uncategorized.unassigned(t, part) { return String(localized: "Unassigned") }
        return categories[part.text("categoryId")] ?? String(localized: "Uncategorized")
    }
    return entries.map { entry -> TransactionLine in
        let t = entry.transaction
        let amount = entry.amount(for: account)
        let transferId = t.text("transferAccountId")
        // Seen from the receiving account, a transfer shows its own side's memo and flag.
        let reverse = !account.isEmpty && transferId == account
        let source = reverse ? t["transferSource"] : JSON.null
        let other = reverse ? t.text("accountId") : transferId
        let otherAccount = accounts[other]
        let splits = t.rows("splits")
        var chips: [TransactionLine.Chip] = []
        if splits.count > 1 {
            for (i, part) in splits.prefix(2).enumerated() {
                let needs = entry.needsCategory.contains(i)
                chips.append(.init(text: "\(needs ? String(localized: "Needs a category") : splitName(t, part)) \(money(part.long("amount"), currency))", attention: needs))
            }
            if splits.count > 2 { chips.append(.init(text: AppLanguage.leftToRight("+\(splits.count - 2)"), attention: false)) }
        } else if entry.needsCategory.contains(0) {
            chips = [.init(text: String(localized: "Needs a category"), attention: true)]
        } else if let first = splits.first {
            if uncategorized.unassigned(t, first) { chips = [.init(text: String(localized: "Unassigned"), attention: false)] }
            else if !first.text("categoryId").isEmpty { chips = [.init(text: categories[first.text("categoryId")] ?? String(localized: "Category"), attention: false)] }
        }
        // Money back, after the categories: how much of spending has come back, or that it's money back.
        switch entry.reimbursed {
        case .full: chips.append(.init(text: String(localized: "Reimbursed"), attention: false, positive: true))
        case .partial(let back): chips.append(.init(text: String(localized: "\(money(back, currency)) reimbursed"), attention: false, positive: true))
        default: if entry.reimbursement { chips.append(.init(text: String(localized: "Reimbursement"), attention: false, positive: true)) }
        }
        let statuses = account.isEmpty ? [entry.status] : entry.accountStatuses[account] ?? [entry.status]
        return TransactionLine(
            id: entry.id, date: entry.date,
            payee: !transferId.isEmpty ? transferLabel(amount: amount, otherAccount?.text("name")) : (t.text("payee").isEmpty ? String(localized: "No payee") : t.text("payee")),
            transfer: !transferId.isEmpty, card: !transferId.isEmpty && otherAccount?.text("kind") == "credit", otherAccount: other,
            amount: amount, amountText: AppLanguage.leftToRight((amount > 0 ? "+" : "") + money(amount, currency)), chips: chips,
            accountName: account.isEmpty ? accounts[t.text("accountId")]?.text("name") ?? "" : "",
            memo: source.text("memo").isEmpty ? t.text("memo") : source.text("memo"),
            cleared: statuses.first ?? entry.status, future: entry.date > today,
            flag: reverse ? source.text("flag_color") : entry.flag, approved: entry.approved, reimbursable: entry.reimbursed != nil)
    }
}

/// Lines in day sections when sorted by date; one section of them otherwise.
private func registerSections(_ lines: [TransactionLine], order: String, monthFirst: Bool) -> [DaySection] {
    guard order == "newest" || order == "oldest" else { return [DaySection(id: "all", label: "", lines: lines)] }
    var sections: [DaySection] = []
    for line in lines {
        if sections.last?.id == line.date { sections[sections.count - 1].lines.append(line) }
        else { sections.append(DaySection(id: line.date, label: Dates.dayLabel(line.date, monthFirst: monthFirst), lines: [line])) }
    }
    return sections
}

/// One register's lines (an account's, or all of them), formatted once per snapshot: each filter
/// then only picks and orders them, quickly enough to do as the filter changes, so its rows arrive
/// with it rather than a moment after (or, worse, another filter's rows staying meanwhile).
private struct RegisterBase: Sendable {
    var index: RegisterIndex
    var lines: [String: TransactionLine]
    var monthFirst: Bool

    init(index: RegisterIndex, account: String, budget: JSON, today: String) {
        self.index = index
        let mine = account.isEmpty ? index.entries : index.entries.filter { $0.accountAmounts[account] != nil }
        lines = Dictionary(registerLines(mine, account: account, budget: budget, today: today).map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        monthFirst = budget.text("dateFormat") == "mdy"
    }

    func shown(_ filter: RegisterIndex.Filter, schedules: [JSON]) -> RegisterShown {
        let picked = index.matching(filter).compactMap { lines[$0.id] }
        return RegisterShown(sections: registerSections(picked, order: filter.order, monthFirst: monthFirst),
                             awaiting: index.awaitingApproval(filter.account), schedules: filter.search.isEmpty ? schedules : [])
    }
}

/// What the register shows for a filter: its rows, how many of the account's wait for approval,
/// and the schedules above them, all from one snapshot, so a schedule entered leaves as its
/// transaction arrives and the notice changes with the rows.
private struct RegisterShown {
    var sections: [DaySection]
    var awaiting: Int
    var schedules: [JSON]
}

extension TransactionsList {
    static let page = "register"

    /// The base for an account's register at the budget's snapshot, kept for every register on
    /// it (the index under it is shared by all accounts').
    @MainActor fileprivate static func base(_ store: BudgetStore, account: String) async -> RegisterBase? {
        guard let budget = store.budget else { return nil }
        // Its lines say which are in the future, so the day is part of what they're of.
        let keep = PageKeep.shared, owner = store.pageOwner, version = DayVersion(store.version)
        if let kept: PageKeep.Kept<RegisterBase> = keep.kept("register.base", scope: account, owner: owner), kept.version == AnyHashable(version) {
            return kept.value
        }
        let kept: PageKeep.Kept<RegisterIndex>? = keep.kept("register.index", scope: "", owner: owner)
        let held = kept?.version == AnyHashable(version) ? kept?.value : nil
        let today = version.today
        let built = await Task.detached(priority: .userInitiated) { () -> (RegisterIndex, RegisterBase) in
            let index = held ?? RegisterIndex(budget: budget)
            return (index, RegisterBase(index: index, account: account, budget: budget, today: today))
        }.value
        // Each holds a copy of the whole budget and is only ever used at its own snapshot: the
        // last snapshot's go as these are kept.
        keep.keep("register.index", scope: "", version: version, owner: owner, built.0, onlyThisVersion: true)
        keep.keep("register.base", scope: account, version: version, owner: owner, built.1, onlyThisVersion: true)
        return built.1
    }

    /// A filter's rows at the budget's snapshot, where its base is in hand: quick enough to work
    /// out as the filter changes.
    @MainActor fileprivate static func instant(_ store: BudgetStore, _ filter: RegisterIndex.Filter, schedules: [JSON]) -> RegisterShown? {
        guard let kept: PageKeep.Kept<RegisterBase> = PageKeep.shared.kept("register.base", scope: filter.account, owner: store.pageOwner),
              kept.version == AnyHashable(DayVersion(store.version)) else { return nil }
        return kept.value.shown(filter, schedules: schedules)
    }

    @MainActor fileprivate static func load(_ store: BudgetStore, _ filter: RegisterIndex.Filter, schedules: [JSON]) async -> RegisterShown {
        guard let base = await base(store, account: filter.account) else { return RegisterShown(sections: [], awaiting: 0, schedules: []) }
        return await Task.detached(priority: .userInitiated) { base.shown(filter, schedules: schedules) }.value
    }

    /// The schedules over a register: an account's (or all), unless it shows one category.
    @MainActor fileprivate static func schedules(_ store: BudgetStore, category: String, account: String) -> [JSON] {
        guard category.isEmpty, let budget = store.budget else { return [] }
        return budget.rows("schedules").filter { schedule in
            // A schedule with no next date has finished.
            let t = schedule["transaction"]
            return !schedule.text("nextDate").isEmpty && t.isObject
                && (account.isEmpty || t.text("accountId") == account || t.text("transferAccountId") == account)
        }
        .sorted { ($0.flag("paused") ? 1 : 0, $0.text("nextDate")) < ($1.flag("paused") ? 1 : 0, $1.text("nextDate")) }
    }
}

extension PageWarm {
    /// The Transactions tab's register as it opens (every account, no filters), made while another tab is open.
    static func register(_ store: BudgetStore) -> Page? {
        let filter = RegisterIndex.Filter()
        let schedules = TransactionsList.schedules(store, category: "", account: "")
        return Page(name: TransactionsList.page, scope: filter, version: store.pageVersion) {
            await TransactionsList.load(store, filter, schedules: schedules)
        }
    }
}

/// A transfer's payee line: "To: Savings" for money going out, "From: Savings" for money coming in.
private func transferLabel(amount: Int64, _ account: String?) -> String {
    let name = account ?? String(localized: "Account")
    return amount < 0 ? String(localized: "To: \(name)") : String(localized: "From: \(name)")
}

/// Date range presets, as the desktop's register offers them.
private let datePresets: [(id: String, label: String)] = [
    ("thisMonth", String(localized: "This month")), ("lastMonth", String(localized: "Last month")),
    ("last3", String(localized: "Last 3 months")), ("last6", String(localized: "Last 6 months")),
    ("last12", String(localized: "Last 12 months")), ("ytd", String(localized: "Year to date")), ("lastYear", String(localized: "Last year")),
]

private func datePreset(_ id: String) -> (String, String) {
    let now = Dates.currentMonth
    func months(_ back: Int) -> (String, String) { (Dates.monthBounds(Dates.addMonths(now, -back)).0, Dates.monthBounds(now).1) }
    switch id {
    case "thisMonth": return months(0)
    case "lastMonth": return Dates.monthBounds(Dates.addMonths(now, -1))
    case "last3": return months(2)
    case "last6": return months(5)
    case "last12": return months(11)
    case "ytd": return ("\(now.prefix(4))-01-01", Dates.monthBounds(now).1)
    case "lastYear":
        let year = Dates.year(now) - 1
        return ("\(year)-01-01", "\(year)-12-31")
    default: return ("", "")
    }
}

private func dateRangeLabel(_ from: String, _ through: String) -> String {
    switch (from.isEmpty, through.isEmpty) {
    case (false, false): return "\(Dates.shortDay(from)) – \(Dates.shortDay(through))"
    case (false, true): return String(localized: "From \(Dates.shortDay(from))")
    case (true, false): return String(localized: "Through \(Dates.shortDay(through))")
    default: return String(localized: "Any date")
    }
}

private func bulkAction(_ ids: Set<String>, _ operation: String, _ value: String, _ account: String) -> JSON {
    ["type": "bulk", "ids": JSON(Array(ids)), "operation": .string(operation), "value": .string(value), "accountId": .string(account.isEmpty ? "all" : account)]
}

/// "1 transaction", "3 transactions".
func transactionCount(_ count: Int) -> String {
    String(localized: "transactions.inSentence", defaultValue: "\(count) transactions", locale: .app,
           comment: "A number of transactions inside a sentence (“Delete 3 transactions?”).")
}

/// A CSV file for the share sheet and Files.
struct TextFile: FileDocument {
    static var readableContentTypes: [UTType] { [.commaSeparatedText, .json, .plainText] }
    var data: Data
    init(data: Data) { self.data = data }
    init(configuration: ReadConfiguration) throws { data = configuration.file.regularFileContents ?? Data() }
    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper { FileWrapper(regularFileWithContents: data) }
}

/// Transactions: the days as sections with the date written out, each transaction its payee and
/// amount over its categories as chips, the account and the memo. An account's transactions lead
/// with its balances. Search and filters are in the navigation bar; Select edits many at once.
struct TransactionsList: View {
    @Environment(BudgetStore.self) private var store
    @Environment(SyncCoordinator.self) private var sync
    var target: RegisterTarget

    @State private var search = ""
    @State private var query = ""
    @State private var status = ""
    @State private var flag = ""
    @State private var category: String
    @State private var from: String
    @State private var through: String
    @State private var order = "newest"
    /// The rows for the filter in force, with the approvals notice and schedules that go with them
    /// (`RegisterShown`). Kept per filter, so the register opens on them; another filter's rows
    /// never stand in for these.
    @State private var shown = Loaded<RegisterShown>()
    /// For a moment once the last transaction waiting is approved, the notice says so before it goes.
    @State private var allApproved = false
    /// Only the first screenfuls of rows are laid out as the register first shows, the rest just
    /// after: every row of a long register at once held the page back by half a second.
    @State private var allRows = false
    @State private var selecting = false
    @State private var selected: Set<String> = []
    @State private var editing: TransactionEditorRequest?
    @State private var accountForm: AccountFormRequest?
    @State private var reconciling: JSON?
    @State private var bulkCategory = false
    @State private var categorizing: String?
    @State private var bulkText: BulkTextRequest?
    @State private var moreFilters = false
    @State private var addCompact = false
    @State private var pickingCategory = false
    @State private var minimum = ""
    @State private var maximum = ""
    @State private var confirmDelete = false
    @State private var exportFile: TextFile?
    @State private var exporting = false
    @Environment(\.horizontalSizeClass) private var widthClass
    @State private var showAllScheduled = false
    /// Whether the schedules atop the register start unfolded: a preference, on unless turned off.
    @State private var scheduledOpen = UserDefaults.standard.object(forKey: "showUpcoming") as? Bool ?? true
    @State private var paying: String?
    /// The spending whose money back is being recorded (ReimburseSheet).
    @State private var reimbursing: String?
    @State private var loanFor: String?
    /// A loan whose payment is being recorded, from its register's loan card.
    @State private var recordingLoan: String?
    @State private var editingSchedule: IdentifiedJSON?
    @State private var jump: RegisterTarget?
    @State private var importing = false
    /// An investment account's card opens the Interactive Brokers screen, or a review of its deposits.
    @State private var connectingBroker = false
    /// An investment account's page of performance and holdings, pushed over its register (HoldingsPage.swift).
    @State private var holdingsOpen = false
    @State private var deposits: DepositsRequest?
    /// A positions file or a typed value being brought into an investment account (HoldingsSetup.swift).
    @State private var holdingsSetup = HoldingsSetupState()
    /// "Not now" was answered to the offer to set an investment account up.
    @AppStorage(Investments.promptHiddenKey) private var brokerPromptHidden = false
    @State private var asking: AssistantRequest?
    /// On a wide window, where a transaction opens beside this list (the Transactions tab's pane).
    @Environment(\.editorPane) private var pane
    /// The transactions a card of the assistant asked to see: the list shows them alone, as a
    /// filter that Clear takes off.
    @State private var only: Set<String>

    init(target: RegisterTarget) {
        self.target = target
        _category = State(initialValue: target.category)
        _from = State(initialValue: target.from)
        _through = State(initialValue: target.through)
        _only = State(initialValue: Set(target.only))
        _search = State(initialValue: target.search)
    }

    private var filter: RegisterIndex.Filter {
        let low = minimum.isEmpty ? nil : try? Money.parse(minimum)
        let high = maximum.isEmpty ? nil : try? Money.parse(maximum)
        return RegisterIndex.Filter(account: target.account, status: status, category: category, flag: flag, from: from, through: through,
                                    minimum: low, maximum: high,
                                    invalidAmount: !minimum.isEmpty && low == nil || !maximum.isEmpty && high == nil,
                                    search: query, order: order, only: only)
    }

    private var account: JSON? { target.account.isEmpty ? nil : store.budget?.row("accounts", id: target.account) }
    /// The Transactions tab's own register (not an account's or a category's): it has the page's
    /// help and tour.
    private var tabRoot: Bool { target.account.isEmpty && target.category.isEmpty }
    /// A stop of the Transactions page's tour, on the tab's own register.
    private func stop(_ id: String) -> GuideStop? { tabRoot && !selecting ? GuideStop(page: "transactions", id: id) : nil }
    private var sections: [DaySection]? { shown.value?.sections }
    /// The line naming the filters in force, with Clear.
    private var filterLine: String? { !from.isEmpty || !through.isEmpty || activeFilters > 0 ? filterSummary : nil }

    private var title: String {
        if let account { return account.text("name") }
        switch category {
        case NeedsCategory: return String(localized: "Uncategorized")
        case Unassigned: return String(localized: "Unassigned")
        case "": return String(localized: "Transactions")
        default: return store.budget?.row("categories", id: category)?.text("name") ?? String(localized: "Category")
        }
    }

    /// The export's file name, in English whatever the app's language, as file names stay.
    private var exportName: String {
        if let account { return "UrBudget \(account.text("name")).csv" }
        switch category {
        case NeedsCategory: return "UrBudget Uncategorized.csv"
        case Unassigned: return "UrBudget Unassigned.csv"
        case "": return "UrBudget Transactions.csv"
        default: return "UrBudget \(store.budget?.row("categories", id: category)?.text("name") ?? "Category").csv"
        }
    }

    /// The title, or how many are selected while selecting.
    private var screenTitle: String {
        selecting ? String(localized: "\(selected.count) selected", locale: .app) : title
    }

    /// What the selected transactions add up to, under their count, as on Android.
    private var selectionTotal: String {
        guard selecting, !selected.isEmpty else { return "" }
        let total = sections?.flatMap(\.lines).filter { selected.contains($0.id) }.reduce(Int64(0)) { $0 + $1.amount } ?? 0
        return AppLanguage.leftToRight(money(total, store.currency))
    }

    /// The list with its bar, search and selection dock; `body` adds the sheets. In two parts so an
    /// older Xcode (CI's 26.6) type-checks each in reasonable time.
    private var decorated: some View {
        list
            // Messages stand above a selection's actions, where the tab bar was.
            .toastFloor()
            .barTitle(Text(screenTitle), large: target.account.isEmpty && target.category.isEmpty && !selecting)
            .barSubtitle(selectionTotal)
            .searchable(text: $search, prompt: "Payee, category, memo, amount")
            .searchMinimized()
            .toolbar { toolbar }
            // The page's tour, from its help: the tab's own register only.
            .startsGuideTour(tabRoot ? "transactions" : "", prepare: endSelection)
            // The selection's dock stands where a phone's tabs are; tabs along the top or the side stay.
            .tabBarHidden(selecting && widthClass == .compact)
            .overlay(alignment: .bottomTrailing) { if !selecting { AddTransactionButton(account: target.account, compact: addCompact, guide: stop("add")) } }
            // What can be done to a selection, each action under its name, where the tabs were:
            // a toolbar would show the symbols alone.
            .safeAreaInset(edge: .bottom) {
                if selecting {
                    VStack(spacing: 6) {
                        // Beside a form the bar is too narrow for its title, so the count stands here.
                        if widthClass != .compact {
                            Text([screenTitle, selectionTotal].filter { !$0.isEmpty }.joined(separator: " · "))
                                .font(.footnote.weight(.semibold)).monospacedDigit().lineLimit(1)
                        }
                        HStack(spacing: 0) { selectionActions }
                    }
                        .buttonStyle(.plain)
                        .foregroundStyle(Color.primary)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 8)
                        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 24, style: .continuous))
                        .overlay { RoundedRectangle(cornerRadius: 24, style: .continuous).strokeBorder(Color.urHairline.opacity(0.6)) }
                        .shadow(color: .black.opacity(0.12), radius: 12, y: 4)
                        .padding(.horizontal, 12)
                        .padding(.bottom, 4)
                        .transition(.move(edge: .bottom).combined(with: .opacity))
                }
            }
            .animation(.snappy(duration: 0.25), value: selecting)
            .startPaneContent()
            .task(id: search) {
                // Typing settles for a moment before the list recomputes.
                if !search.isEmpty { try? await Task.sleep(for: .milliseconds(150)) }
                if !Task.isCancelled { query = search }
            }
            .loadPage(Self.page, scope: filter, version: store.pageVersion, into: $shown,
                      instant: { [filter, schedules] in Self.instant(store, filter, schedules: schedules) }) { [filter, schedules] in
                await Self.load(store, filter, schedules: schedules)
            }
            .onChange(of: shown.value?.awaiting) { before, now in
                // The last one waiting was just approved: the notice says so for a moment before it goes.
                if (before ?? 0) > 0, now == 0, shown.current { withAnimation(.snappy) { allApproved = true } }
            }
            .onChange(of: shown.stamp) { _, _ in openLaunchRoute() }
            .task {
                // The rest of the rows once the first have been drawn.
                guard !allRows else { return }
                await Task.yield()
                allRows = true
            }
            .task(id: allApproved) {
                guard allApproved, (try? await Task.sleep(for: .seconds(1.6))) != nil else { return }
                withAnimation(.snappy) { allApproved = false }
            }
    }

    /// The register with the sheets that record or change one thing. Kept apart from `body` so
    /// the compiler checks two shorter chains (a long one times out on older Xcodes).
    private var withSheets: some View {
        decorated
            .cover(item: $editing) { TransactionEditor(request: $0) }
            .navigationDestination(item: $jump) { TransactionsList(target: $0) }
            .sheet(item: Binding(get: { paying.map { IdentifiedText(value: $0) } }, set: { paying = $0?.value })) { CardPaymentSheet(accountId: $0.value) }
            .sheet(item: Binding(get: { reimbursing.map { IdentifiedText(value: $0) } }, set: { reimbursing = $0?.value })) { ReimburseSheet(expenseId: $0.value) }
            .sheet(item: Binding(get: { loanFor.map { IdentifiedText(value: $0) } }, set: { loanFor = $0?.value })) { LoanEditor(accountId: $0.value) }
            .sheet(item: Binding(get: { recordingLoan.map { IdentifiedText(value: $0) } }, set: { recordingLoan = $0?.value })) { loanPayment($0.value) }
            .sheet(item: $editingSchedule) { ScheduleEditor(schedule: $0.value) }
            .sheet(isPresented: $importing) { BankFileImportView(account: target.account) }
            .assistant($asking)
            .sheet(item: $accountForm) { AccountForm(request: $0) }
            .sheet(item: Binding(get: { reconciling.map { IdentifiedJSON(value: $0) } }, set: { reconciling = $0?.value })) { ReconcileSheet(account: $0.value) }
    }

    var body: some View {
        withSheets
            .sheet(isPresented: $bulkCategory) {
                NavigationStack {
                    CategoryPicker(title: String(localized: "Categorize \(selected.count)", locale: .app), month: Dates.currentMonth, selected: "",
                                   includeUnassigned: true, includePayment: false) { id in
                        bulkCategory = false
                        onSelection("category", id) { String(localized: "Categorized \($0) as \(categoryName(id)).") }
                    }
                    .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { bulkCategory = false } } }
                }
            }
            .sheet(item: Binding(get: { categorizing.map { IdentifiedText(value: $0) } }, set: { categorizing = $0?.value })) { item in
                NavigationStack {
                    CategoryPicker(title: String(localized: "Category"), month: Dates.currentMonth, selected: "", includeUnassigned: true, includePayment: false) { id in
                        categorizing = nil
                        bulk([item.value], "category", id, done: String(localized: "Categorized \(payee(item.value)) as \(categoryName(id))."))
                    }
                    .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { categorizing = nil } } }
                }
            }
            .sheet(item: $bulkText) { request in
                BulkTextSheet(request: request, count: selected.count) { value in
                    let ids = selected
                    try await store.committingWorkflow(bulkAction(ids, request.operation, value, target.account))
                    let changed = transactionCount(ids.count)
                    store.showToast(request.operation == "payee" ? String(localized: "Changed the payee of \(changed).")
                                    : String(localized: "Changed the memo of \(changed)."), undo: true)
                    endSelection()
                }
            }
            .sheet(isPresented: $pickingCategory) {
                NavigationStack {
                    CategoryPicker(title: String(localized: "register.showCategory", defaultValue: "Show category", comment: "Shows one category's transactions."), month: Dates.currentMonth, selected: category, includeUnassigned: true) { id in
                        category = id
                        pickingCategory = false
                    }
                    .toolbar {
                        ToolbarItem(placement: .cancellationAction) { Button("Cancel") { pickingCategory = false } }
                        if !category.isEmpty {
                            ToolbarItem(placement: .confirmationAction) { Button("All categories") { category = ""; pickingCategory = false } }
                        }
                    }
                }
            }
            .sheet(isPresented: $moreFilters) {
                RegisterFiltersSheet(minimum: $minimum, maximum: $maximum, from: $from, through: $through)
            }
            .confirmationDialog("Delete \(transactionCount(selected.count))?", isPresented: $confirmDelete, titleVisibility: .visible) {
                Button("Delete", role: .destructive) { onSelection("delete") { String(localized: "Deleted \($0).") } }
            } message: {
                Text("Both sides of transfers are removed too. You can undo this.")
            }
            .fileExporter(isPresented: $exporting, document: exportFile, contentType: .commaSeparatedText, defaultFilename: exportName) { _ in }
    }

    /// A bulk workflow on `ids`; once it's saved, `done` (if any) says what changed, with Undo.
    private func bulk(_ ids: Set<String>, _ operation: String, _ value: String = "", done: String? = nil) {
        store.workflow(bulkAction(ids, operation, value, target.account)) {
            if let done { store.showToast(done, undo: true) }
        }
    }

    /// A bulk workflow on the selection, which ends; `done` words the message from the count.
    private func onSelection(_ operation: String, _ value: String = "", done: (String) -> String) {
        let ids = selected
        endSelection()
        bulk(ids, operation, value, done: done(transactionCount(ids.count)))
    }

    private func payee(_ id: String) -> String {
        sections?.lazy.flatMap(\.lines).first { $0.id == id }?.payee ?? String(localized: "the transaction")
    }

    private func approveAll() {
        // The ones waiting now, from the budget as it stands: what's on screen may be a moment old.
        guard let budget = store.budget else { return }
        let ids = RegisterIndex.awaitingApproval(in: budget, account: target.account)
        guard !ids.isEmpty else { return }
        bulk(ids, "approve", done: String(localized: "Approved \(transactionCount(ids.count))."))
    }

    /// Debug builds can open the register selecting (`-open select`), its filters, or the first
    /// spending's Reimburse sheet (`-open reimburse`), for screenshots.
    private func openLaunchRoute() {
        guard let built = sections else { return }
        if LaunchRoute.open == "select" {
            LaunchRoute.open = nil
            selecting = true
            selected = Set(built.flatMap(\.lines).prefix(2).map(\.id))
        } else if LaunchRoute.open == "filters" {
            LaunchRoute.open = nil
            moreFilters = true
        } else if LaunchRoute.open?.hasPrefix("reimburse") == true {
            // The sheet reads the rest of the route (`-open reimbursePartial`) and clears it.
            reimbursing = built.flatMap(\.lines).first { $0.reimbursable }?.id
        }
    }

    private var schedules: [JSON] { Self.schedules(store, category: category, account: target.account) }

    /// The sections holding the first rows, enough to fill a tall window twice over.
    private static func firstRows(_ sections: [DaySection], count: Int = 40) -> [DaySection] {
        var left = count
        var shown: [DaySection] = []
        for section in sections where left > 0 {
            var part = section
            part.lines = Array(section.lines.prefix(left))
            left -= part.lines.count
            shown.append(part)
        }
        return shown
    }

    /// The Scheduled band: how many there are, what the next 30 days bring in and take out, and
    /// a tap folds them away.
    private func scheduledBand(_ schedules: [JSON], currency: String) -> some View {
        let horizon = Dates.addDays(Dates.today, 30)
        let soon = schedules.filter { !$0.flag("paused") && $0.text("nextDate") <= horizon }.map { schedule -> Int64 in
            let t = schedule["transaction"]
            return !target.account.isEmpty && t.text("transferAccountId") == target.account ? -t.long("amount") : t.long("amount")
        }
        let incoming = soon.filter { $0 > 0 }.reduce(0, +), outgoing = soon.filter { $0 < 0 }.reduce(0, +)
        let figures = [incoming != 0 ? AppLanguage.leftToRight("+" + money(incoming, currency)) : nil,
                       outgoing != 0 ? AppLanguage.leftToRight(money(outgoing, currency)) : nil].compactMap { $0 }
        return Button { withAnimation { scheduledOpen.toggle() } } label: {
            HStack(spacing: 6) {
                Image(systemName: "chevron.right").font(.caption.weight(.bold)).foregroundStyle(Color.secondary)
                    .rotationEffect(.degrees(scheduledOpen ? 90 : 0)).flipsForRightToLeftLayoutDirection(true)
                Text("Scheduled · \(schedules.count)").font(.body.weight(.bold)).foregroundStyle(Color.primary)
                Spacer(minLength: 8)
                if !figures.isEmpty {
                    Text("30 days: \(figures.joined(separator: "  "))").font(.subheadline.weight(.semibold)).monospacedDigit()
                        .foregroundStyle(Color.secondary).lineLimit(1).minimumScaleFactor(0.8)
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityHint(scheduledOpen ? "Folds the scheduled transactions away" : "Shows the scheduled transactions")
        .listBand(minHeight: 44)
    }

    private var activeFilters: Int {
        [status, flag, minimum, maximum].count { !$0.isEmpty } + (order != "newest" ? 1 : 0) + (from.isEmpty && through.isEmpty ? 0 : 1)
            + (category.isEmpty || category == target.category ? 0 : 1) + (only.isEmpty ? 0 : 1)
    }

    private var list: some View {
        let currency = store.currency
        let toApprove = shown.value?.awaiting ?? 0
        let schedules = shown.value?.schedules ?? []
        return AppList {
            if let account, !selecting {
                Section {
                    AccountSummary(account: account, reconcile: { reconciling = account }, edit: { accountForm = AccountFormRequest(account: account) },
                                   pay: { paying = account.text("id") }, loan: { loanFor = account.text("id") },
                                   record: { recordingLoan = account.text("id") }, importFile: { importing = true })
                }
                .listRowSeparator(.hidden)
                .listRowInsets(EdgeInsets(top: 8, leading: 16, bottom: 10, trailing: 16))
                .listRowBackground(Color.groupedBackground)
            }
            // What an investment account holds, as its broker reports it (Holdings.swift).
            if let account, !selecting, let held = Investments.holdings(store.budget, account: target.account) {
                Section {
                    HoldingsCard(account: account, holdings: held, connect: { connectingBroker = true }, review: { deposits = $0 },
                                 fromFile: { holdingsSetup.pick(account) }, typeValue: { holdingsSetup.sheet = .typed(account: account) }, open: { holdingsOpen = true })
                }
                .listRowSeparator(.hidden)
                .listRowInsets(EdgeInsets(top: 0, leading: 16, bottom: 10, trailing: 16))
                .listRowBackground(Color.groupedBackground)
            }
            // An investment account nothing fills is asked about once; "Not now" puts the question away.
            if let account, !selecting, !brokerPromptHidden, Investments.promptable(account, budget: store.budget) {
                Section {
                    BrokerPrompt(setUp: { holdingsSetup.choosing = account }, dismiss: { brokerPromptHidden = true })
                }
                .listRowSeparator(.hidden)
                .listRowInsets(EdgeInsets(top: 0, leading: 16, bottom: 10, trailing: 16))
                .listRowBackground(Color.groupedBackground)
            }
            if let filterLine {
                Section {
                    HStack {
                        Image(systemName: "line.3.horizontal.decrease.circle.fill").foregroundStyle(Color.urAccent)
                        Text(filterLine).font(.subheadline).lineLimit(2)
                        Spacer()
                        Button("Clear") { clearFilters() }.font(.subheadline.weight(.semibold)).buttonStyle(.borderless)
                    }
                }
                .plainRow()
                .listRowSeparator(.hidden)
                .listRowBackground(Color.groupedBackground)
            }
            if (toApprove > 0 || allApproved && status != "approval") && !selecting {
                Section {
                    if toApprove > 0 {
                        // One thing to do at a time, so the count stays on one line: Review first, and
                        // Approve all once they're the ones on screen.
                        Notice(text: String(localized: "\(toApprove) transactions to approve", locale: .app), tone: "info", icon: "checkmark.seal",
                               action: status == "approval" ? nil : String(localized: "Review"),
                               secondary: status == "approval" ? .init(label: String(localized: "Approve all"), action: approveAll) : nil) { status = "approval" }
                    } else {
                        Notice(text: String(localized: "All transactions approved"), tone: "positive", icon: "checkmark.circle.fill")
                    }
                }
                .listRowSeparator(.hidden)
                .listRowInsets(EdgeInsets(top: 6, leading: 16, bottom: 10, trailing: 16))
                .listRowBackground(Color.groupedBackground)
                // Its count is the held rows' until theirs arrive.
                .heldStill(shown.held)
            }
            if !schedules.isEmpty && !selecting {
                Section {
                    if scheduledOpen {
                        ForEach(showAllScheduled ? schedules : Array(schedules.prefix(3)), id: \.idText) { schedule in
                            ScheduleLine(schedule: schedule, account: target.account, currency: currency) { editingSchedule = IdentifiedJSON(value: schedule) }
                        }
                        if schedules.count > 3 {
                            Button(showAllScheduled ? "Show fewer" : "Show \(schedules.count - 3) more") { withAnimation { showAllScheduled.toggle() } }
                                .font(.subheadline.weight(.semibold)).foregroundStyle(Color.urAccent)
                        }
                    }
                } header: {
                    scheduledBand(schedules, currency: currency)
                }
                .plainRow()
                // A schedule just entered stays listed until the rows with its transaction
                // arrive; entering it again meanwhile would enter its next date.
                .heldStill(shown.held)
            }
            if let sections {
                if sections.isEmpty || sections.allSatisfy(\.lines.isEmpty) {
                    Section {
                        if status == "approval" && query.isEmpty && toApprove == 0 {
                            // Reviewing what waits for approval, once the last of it is approved.
                            EmptyState(title: String(localized: "All transactions approved"), detail: String(localized: "Nothing is waiting for approval."),
                                       symbol: "checkmark.seal", action: String(localized: "Show all transactions")) { status = "" }
                        } else if !query.isEmpty || activeFilters > 0 {
                            EmptyState(title: String(localized: "No matches"), detail: String(localized: "Nothing matches this search and these filters."),
                                       symbol: "magnifyingglass", action: String(localized: "Clear filters")) { search = ""; clearFilters() }
                        } else {
                            EmptyState(title: String(localized: "No transactions here"),
                                       detail: String(localized: "Add a purchase, income, or a transfer to see your money in motion."),
                                       symbol: "arrow.left.arrow.right",
                                       action: account?.flag("archived") == true ? nil : String(localized: "Add a transaction")) {
                                edit(TransactionEditorRequest(account: target.account))
                            }
                        }
                    }
                    .plainRow()
                }
                let first = sections.first { !$0.lines.isEmpty }?.lines.first?.id
                ForEach(allRows ? sections : Self.firstRows(sections)) { section in
                    Section {
                        ForEach(section.lines) { line in row(line).guideTarget(line.id == first ? stop("row") : nil) }
                    } header: {
                        if !section.label.isEmpty { Text(section.label).font(.body.weight(.bold)).foregroundStyle(Color.primary).listBand(minHeight: 44) }
                    }
                    // Rows stay in use while an edit's rows are worked out: what a row does reads
                    // its transaction by id when it runs, not the row's moment-old copy.
                }
            }
            Color.clear.frame(height: 64).listRowSeparator(.hidden).listRowBackground(Color.clear)
        }
        .listStyle(.plain)
        .pageGround()
        .pageProgress(shown)
        .shrinksAddButton($addCompact)
        .refreshable {
            store.foreground(force: true)
            await sync.syncAutomatically()
        }
        .navigationDestination(isPresented: $connectingBroker) { InvestmentsView() }
        .navigationDestination(isPresented: $holdingsOpen) {
            if let account { HoldingsPageView(account: account) }
        }
        .sheet(item: $deposits) { request in DepositsReview(request: request) {} }
        .holdingsSetup($holdingsSetup) { connectingBroker = true }
    }

    private var filterSummary: String {
        var parts: [String] = []
        // The ones a card of the assistant named: "Assistant · 3 transactions".
        if !only.isEmpty { parts += [String(localized: "Assistant"), transactionCount(only.count)] }
        if !from.isEmpty || !through.isEmpty { parts.append(dateRangeLabel(from, through)) }
        switch status {
        case "approval": parts.append(String(localized: "Needs approval"))
        case "uncleared": parts.append(String(localized: "Uncleared"))
        case "cleared": parts.append(String(localized: "Cleared"))
        case "reconciled": parts.append(String(localized: "Reconciled"))
        case "notReconciled": parts.append(String(localized: "Not reconciled"))
        default: break
        }
        if flag == "__any" { parts.append(String(localized: "Flagged")) }
        else if !flag.isEmpty { parts.append(String(localized: "Flag: \(flagColorName(flag))")) }
        if category == NeedsCategory && target.category != NeedsCategory { parts.append(String(localized: "Needs a category")) }
        else if !category.isEmpty && category != target.category { parts.append(categoryName(category)) }
        if order != "newest" { parts.append(orderLabel) }
        if !minimum.isEmpty || !maximum.isEmpty { parts.append(amountRange) }
        return parts.joined(separator: " · ")
    }

    private var orderLabel: String {
        switch order {
        case "oldest": return String(localized: "Oldest first")
        case "amount": return String(localized: "By amount")
        case "payee": return String(localized: "By payee")
        default: return order
        }
    }

    private var amountRange: String {
        if minimum.isEmpty { return String(localized: "Up to \(maximum)") }
        if maximum.isEmpty { return String(localized: "At least \(minimum)") }
        return String(localized: "\(minimum) to \(maximum)")
    }

    private func categoryName(_ id: String) -> String {
        id == Unassigned ? String(localized: "Unassigned") : store.budget?.row("categories", id: id)?.text("name") ?? String(localized: "Category")
    }

    private func clearFilters() {
        status = ""; flag = ""; order = "newest"; from = ""; through = ""; category = target.category; minimum = ""; maximum = ""; only = []
    }

    /// Opens a transaction's form: beside the list where there's room, else over the screen.
    private func edit(_ request: TransactionEditorRequest) {
        if let pane { pane.open(request) } else { editing = request }
    }

    private func row(_ line: TransactionLine) -> some View {
        let isSelected = selected.contains(line.id)
        return TransactionRow(line: line, selecting: selecting, isSelected: isSelected,
                              toggleCleared: { toggleCleared(line) }, approve: { bulk([line.id], "approve") })
            .contentShape(Rectangle())
            .onTapGesture {
                if selecting {
                    if isSelected { selected.remove(line.id) } else { selected.insert(line.id) }
                } else if let transaction = store.budget?.row("transactions", id: line.id) {
                    edit(TransactionEditorRequest(transaction: transaction, account: target.account))
                }
            }
            .listRowInsets(EdgeInsets(top: 7, leading: 16, bottom: 8, trailing: 10))
            // Selected rows are marked, and so is the one open beside the list.
            .listRowBackground(isSelected || (!selecting && pane?.openId == line.id) ? Color.urAccent.opacity(0.12) : Color.cardBackground)
            .swipeActions(edge: .leading, allowsFullSwipe: true) {
                if line.cleared != "reconciled" && !selecting {
                    Button { toggleCleared(line) } label: {
                        Label(line.cleared == "cleared" ? "Uncleared" : "Cleared", systemImage: line.cleared == "cleared" ? "circle.dashed" : "checkmark.circle")
                    }
                    .tint(.urPositive)
                }
                if !line.approved && !selecting {
                    Button { bulk([line.id], "approve") } label: { Label("Approve", systemImage: "hand.thumbsup") }
                        .tint(.urAccent)
                }
                if line.chips.contains(where: \.attention) && !selecting {
                    Button { categorizing = line.id } label: { Label("Categorize", systemImage: "tag") }.tint(.urWarning)
                }
            }
            .swipeActions(edge: .trailing) {
                if !selecting {
                    Button(role: .destructive) { bulk([line.id], "delete", done: String(localized: "Deleted \(line.payee).")) } label: { Label("Delete", systemImage: "trash") }
                }
            }
            .contextMenu {
                if !selecting {
                    Button {
                        if let transaction = store.budget?.row("transactions", id: line.id) {
                            edit(TransactionEditorRequest(transaction: transaction, account: target.account))
                        }
                    } label: { Label("Edit", systemImage: "pencil") }
                    if line.cleared != "reconciled" {
                        Button { toggleCleared(line) } label: { Label(line.cleared == "cleared" ? "Mark uncleared" : "Mark cleared", systemImage: "checkmark.circle") }
                    }
                    Menu {
                        Button("No flag") { bulk([line.id], "flag") }
                        ForEach(flagChoices(store.budget ?? [:]), id: \.id) { choice in
                            Button(choice.name) { bulk([line.id], "flag", choice.id) }
                        }
                    } label: { Label("Flag", systemImage: "flag") }
                    if !line.transfer {
                        Button { categorizing = line.id } label: { Label("Categorize…", systemImage: "tag") }
                    }
                    if line.reimbursable {
                        Button { reimbursing = line.id } label: { Label("Reimburse", systemImage: "arrow.uturn.backward.circle") }
                    }
                    if line.transfer, line.otherAccount != target.account, let other = store.budget?.row("accounts", id: line.otherAccount) {
                        Button { jump = RegisterTarget(account: line.otherAccount) } label: {
                            Label("Go to \(other.text("name"))", systemImage: "arrow.forward.circle")
                        }
                    }
                    Button { bulk([line.id], "duplicate", done: String(localized: "Duplicated \(line.payee).")) } label: {
                        Label("Duplicate", systemImage: "plus.square.on.square")
                    }
                    Button { ask([line.id]) } label: { Label("Ask the assistant", systemImage: "sparkles") }
                    Button {
                        selecting = true
                        selected = [line.id]
                    } label: { Label("Select", systemImage: "checkmark.circle") }
                    Divider()
                    Button(role: .destructive) { bulk([line.id], "delete", done: String(localized: "Deleted \(line.payee).")) } label: { Label("Delete", systemImage: "trash") }
                }
            }
    }

    /// From the transaction as it is now, not as its row last showed it.
    private func toggleCleared(_ line: TransactionLine) {
        let now = store.budget?.row("transactions", id: line.id).map { t -> String in
            let statuses = target.account.isEmpty ? [t.text("status")] : registerStatuses(t, account: target.account)
            return statuses.first ?? t.text("status")
        } ?? line.cleared
        bulk([line.id], "status", now == "cleared" ? "uncleared" : "cleared")
    }

    /// Recording a payment to a loan with saved details, from its register's loan card.
    @ViewBuilder private func loanPayment(_ id: String) -> some View {
        if let budget = store.budget, let account = budget.row("accounts", id: id),
           let terms = budget.rows("loans").first(where: { $0.text("accountId") == id }) {
            LoanPaymentSheet(account: account, terms: terms)
        }
    }

    /// Opens the assistant about these transactions, saying where it's asked from: all
    /// transactions, or an account's.
    private func ask(_ ids: [String]) {
        asking = AssistantRequest(page: target.account.isEmpty ? "transactions" : "accounts", account: target.account, selected: ids)
    }

    private func endSelection() {
        selected = []
        selecting = false
    }

    @ToolbarContentBuilder private var toolbar: some ToolbarContent {
        if selecting {
            ToolbarItem(placement: .cancellationAction) { Button("Done") { endSelection() } }
            ToolbarItem(placement: .trailingBar) {
                let ids = Set(sections?.flatMap { $0.lines.map(\.id) } ?? [])
                Button(selected == ids ? "Select none" : "Select all") { selected = selected == ids ? [] : ids }
            }
        } else {
            // Selecting starts from the menu, or from holding a row, so the title keeps its room.
            ToolbarItemGroup(placement: .trailingBar) {
                filterMenu
                // An account's or a category's own register keeps the bar's room for its name.
                if tabRoot { AssistantBarButton(page: "transactions") }
                // An account's or a category's register is still said to the assistant from the menu.
                // The page's help is in the menu too: a ? of its own would cut the title short.
                BudgetActionsMenu(place: target.account.isEmpty ? "transactions" : "accounts", account: target.account, category: target.category,
                                  help: tabRoot ? "transactions" : nil)
            }
        }
    }

    /// What can be done to the selected transactions, each under its name.
    @ViewBuilder private var selectionActions: some View {
                let lines = sections?.flatMap(\.lines).filter { selected.contains($0.id) } ?? []
                if lines.contains(where: { !$0.approved }) {
                    Button { onSelection("approve") { String(localized: "Approved \($0).") } } label: { Label("Approve", systemImage: "hand.thumbsup").labelStyle(StackedLabelStyle()) }
                }
                Button { bulkCategory = true } label: { Label("Category", systemImage: "tag").labelStyle(StackedLabelStyle()) }.disabled(selected.isEmpty)
                Button { onSelection("status", "cleared") { String(localized: "Marked \($0) cleared.") } } label: { Label("Cleared", systemImage: "checkmark.circle").labelStyle(StackedLabelStyle()) }
                    .disabled(selected.isEmpty)
                Menu {
                    Button("No flag") { onSelection("flag") { String(localized: "Removed the flag from \($0).") } }
                    ForEach(flagChoices(store.budget ?? [:]), id: \.id) { choice in
                        Button(choice.name) { onSelection("flag", choice.id) { String(localized: "Flagged \($0) \(choice.name).") } }
                    }
                } label: { Label("Flag", systemImage: "flag").labelStyle(StackedLabelStyle()) }
                .disabled(selected.isEmpty)
                Button { confirmDelete = true } label: {
                    Label("Delete", systemImage: "trash").labelStyle(StackedLabelStyle()).foregroundStyle(Color.urNegative)
                }
                .disabled(selected.isEmpty)
                Menu {
                    Button { bulkText = BulkTextRequest(operation: "payee") } label: { Label("Change payee…", systemImage: "storefront") }
                    Button { bulkText = BulkTextRequest(operation: "memo") } label: { Label("Change memo…", systemImage: "text.alignleft") }
                    Button { onSelection("status", "uncleared") { String(localized: "Marked \($0) uncleared.") } } label: {
                        Label("Mark uncleared", systemImage: "circle.dashed")
                    }
                    Button { onSelection("duplicate") { String(localized: "Duplicated \($0).") } } label: {
                        Label("Duplicate", systemImage: "plus.square.on.square")
                    }
                    Button {
                        // In the order they're listed: a message takes the first 200 of them.
                        let listed = sections?.flatMap { $0.lines.map(\.id) } ?? []
                        let ids = listed.filter { selected.contains($0) }
                        ask(ids.isEmpty ? Array(selected) : ids)
                        endSelection()
                    } label: { Label("Ask the assistant", systemImage: "sparkles") }
                } label: { Label("More", systemImage: "ellipsis.circle").labelStyle(StackedLabelStyle()) }
                .disabled(selected.isEmpty)
    }

    private var filterMenu: some View {
        Menu {
            Button { selecting = true } label: { Label("Select", systemImage: "checkmark.circle") }
                .disabled(sections?.allSatisfy(\.lines.isEmpty) ?? true)
            Divider()
            Picker("Status", selection: $status) {
                Text("Any status").tag("")
                Text("Needs approval").tag("approval")
                Text("Uncleared").tag("uncleared")
                Text("Cleared").tag("cleared")
                Text("Reconciled").tag("reconciled")
                Text("Not reconciled").tag("notReconciled")
            }
            .pickerStyle(.menu)
            Picker("Flag", selection: $flag) {
                Text("Any or no flag").tag("")
                Text("Flagged").tag("__any")
                Text("Not flagged").tag("__none")
                ForEach(flagChoices(store.budget ?? [:]), id: \.id) { Text($0.name).tag($0.id) }
            }
            .pickerStyle(.menu)
            Button { moreFilters = true } label: { Label("Amount and custom dates…", systemImage: "slider.horizontal.3") }
            Menu("Dates") {
                Button("Any date") { from = ""; through = "" }
                ForEach(datePresets, id: \.id) { preset in
                    Button(preset.label) { (from, through) = datePreset(preset.id) }
                }
            }
            if target.category.isEmpty {
                Button { pickingCategory = true } label: {
                    Label(category.isEmpty || category == NeedsCategory ? "Category…" : "Category: \(categoryName(category))", systemImage: "tag")
                }
                if target.account.isEmpty {
                    Toggle("Needs a category", isOn: Binding(get: { category == NeedsCategory }, set: { category = $0 ? NeedsCategory : "" }))
                }
            }
            Picker("Sort", selection: $order) {
                Text("Newest first").tag("newest")
                Text("Oldest first").tag("oldest")
                Text("Amount").tag("amount")
                Text("Payee").tag("payee")
            }
            .pickerStyle(.menu)
            Divider()
            Button { export() } label: {
                Label(filtered ? "Export these transactions" : "Export all transactions", systemImage: "square.and.arrow.up")
            }
            .disabled(sections?.allSatisfy(\.lines.isEmpty) ?? true)
        } label: {
            Image(systemName: activeFilters > 0 ? "line.3.horizontal.decrease.circle.fill" : "line.3.horizontal.decrease.circle")
        }
        .accessibilityLabel("Filters and actions")
    }

    /// Whether the list shows less than the whole register, so an export takes just what it shows.
    private var filtered: Bool { !target.account.isEmpty || !category.isEmpty || !query.isEmpty || activeFilters > 0 }

    private func export() {
        var params: JSON = [:]
        if filtered { params["ids"] = JSON(Array(Set(sections?.flatMap { $0.lines.map(\.id) } ?? []))) }
        if !target.account.isEmpty { params["accountId"] = .string(target.account) }
        Task {
            do {
                let csv = try await store.query("exportRegister", params)
                exportFile = TextFile(data: Data(csv.string.utf8))
                exporting = true
            } catch {
                store.error = BudgetStore.readable(error)
            }
        }
    }
}

/// A JSON record that sheets can present by its id.
struct IdentifiedJSON: Identifiable {
    var value: JSON
    var id: String { value.text("id") }
}

private struct TransactionRow: View {
    var line: TransactionLine
    var selecting: Bool
    var isSelected: Bool
    var toggleCleared: () -> Void
    var approve: () -> Void

    /// The cleared mark's column at the row's end; the lines under the amount stop short of it.
    private static let clearedColumn: CGFloat = 34

    var body: some View {
        HStack(alignment: .center, spacing: 10) {
            if selecting {
                Image(systemName: isSelected ? "checkmark.circle.fill" : "circle")
                    .font(.title3)
                    .foregroundStyle(isSelected ? Color.urAccent : .secondary)
            }
            VStack(alignment: .leading, spacing: 5) {
                HStack(spacing: 6) {
                    if line.transfer {
                        Image(systemName: line.card ? "creditcard" : "arrow.left.arrow.right")
                            .font(.caption.weight(.bold)).foregroundStyle(Color.urAccent)
                            .frame(width: 22, height: 22)
                            .background(Color.urAccent.opacity(0.14), in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                    }
                    if !line.flag.isEmpty { FlagDot(color: line.flag) }
                    Text(line.payee).font(.body.weight(.semibold)).lineLimit(1)
                        .foregroundStyle(line.approved ? .primary : Color.urAccent)
                    Spacer(minLength: 8)
                    Text(line.amountText).figure(17, weight: .semibold).lineLimit(1).layoutPriority(1)
                        .foregroundStyle(line.amount > 0 ? Color.urPositive : .primary)
                    // Cleared sits beside the amount it's about, and a tap changes it.
                    if selecting || line.cleared == "reconciled" {
                        ClearedMark(status: line.cleared)
                    } else {
                        Button(action: toggleCleared) { ClearedMark(status: line.cleared) }
                            .buttonStyle(.plain)
                            .accessibilityHint("Changes whether it has cleared")
                    }
                }
                HStack(spacing: 6) {
                    ForEach(line.chips, id: \.self) { chip in
                        // Money back is said in full; the account's name gives way to it first.
                        TagChip(text: chip.text, attention: chip.attention, positive: chip.positive).layoutPriority(chip.positive ? 1 : 0)
                    }
                    Spacer(minLength: 4)
                    if !line.accountName.isEmpty {
                        Text(line.accountName).font(.subheadline).foregroundStyle(Color.secondary).lineLimit(1)
                    }
                    // Approving is a labelled button under the amount, so it never reads as a second cleared mark.
                    if !line.approved && !selecting {
                        Button(action: approve) {
                            Label("Approve", systemImage: "checkmark").font(.footnote.weight(.semibold)).labelStyle(.titleAndIcon)
                                .foregroundStyle(Color.urAccent)
                                .padding(.horizontal, 9).frame(minHeight: 26)
                                .background(Color.urAccent.opacity(0.12), in: Capsule())
                        }
                        .buttonStyle(.plain)
                    }
                    Color.clear.frame(width: Self.clearedColumn - 6, height: 1)
                }
                if !line.memo.isEmpty {
                    Text(line.memo).font(.subheadline).foregroundStyle(Color.secondary).lineLimit(1).padding(.trailing, Self.clearedColumn)
                }
            }
        }
        .padding(.vertical, 3)
        .opacity(line.future ? 0.6 : 1)
        .accessibilityElement(children: .combine)
    }
}

/// A scheduled transaction: payee and amount, category and next date, Enter and Skip.
private struct ScheduleLine: View {
    @Environment(BudgetStore.self) private var store
    var schedule: JSON
    var account: String
    var currency: String
    var edit: () -> Void
    @State private var confirmDelete = false

    var body: some View {
        let t = schedule["transaction"]
        let amount = !account.isEmpty && t.text("transferAccountId") == account ? -t.long("amount") : t.long("amount")
        let paused = schedule.flag("paused")
        let today = Dates.today
        let next = schedule.text("nextDate")
        let due = !paused && next <= today
        let categoryName = categoryLabel(t)
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Image(systemName: "repeat").foregroundStyle(Color.secondary)
                Text(title(t))
                    .font(.body.weight(.semibold)).foregroundStyle(Color.secondary).lineLimit(1)
                Spacer()
                Text(AppLanguage.leftToRight((amount > 0 ? "+" : "") + money(amount, currency))).figure(17, weight: .semibold)
                    .foregroundStyle(amount > 0 ? Color.urPositive : .secondary)
            }
            HStack(spacing: 8) {
                if let categoryName { TagChip(text: categoryName) }
                Text(paused ? String(localized: "Paused") : when(next, today: today, due: due))
                    .font(.subheadline).foregroundStyle(due ? Color.urWarning : .secondary)
                Spacer()
                if !paused {
                    Button("Enter") {
                        store.runCommand("applySchedules", ["through": .string(today), "selected": .string(schedule.text("id"))]) {
                            store.showToast(String(localized: "Entered \(name)."), undo: true)
                        }
                    }
                    .buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small).tint(.urAccent)
                    Button("Skip") {
                        store.runCommand("applySchedules", ["through": .string(today), "selected": .string(schedule.text("id")), "skip": true]) {
                            store.showToast(String(localized: "Skipped \(name) on \(Money.date(next))."), undo: true)
                        }
                    }
                    .buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.small).tint(.secondary)
                }
            }
        }
        .opacity(paused ? 0.55 : 1)
        .contentShape(Rectangle())
        .onTapGesture(perform: edit)
        .contextMenu {
            Button(action: edit) { Label("Edit", systemImage: "pencil") }
            Button { store.upsert("schedules", ["id": .string(schedule.text("id")), "paused": .bool(!paused)]) } label: {
                Label(paused ? "Resume" : "Pause", systemImage: paused ? "play" : "pause")
            }
            Button(role: .destructive) { confirmDelete = true } label: { Label("Delete", systemImage: "trash") }
        }
        .confirmationDialog("Delete the \(name) schedule?", isPresented: $confirmDelete, titleVisibility: .visible) {
            Button("Delete schedule", role: .destructive) {
                store.remove("schedules", id: schedule.text("id")) { store.showToast(String(localized: "Deleted the \(name) schedule."), undo: true) }
            }
        } message: {
            Text("Transactions it already entered stay.")
        }
    }

    /// The payee, else the account a transfer goes to, else "Scheduled".
    private func title(_ t: JSON) -> String {
        if !t.text("payee").isEmpty { return t.text("payee") }
        guard let transferName = store.budget?.row("accounts", id: t.text("transferAccountId"))?.text("name") else { return String(localized: "Scheduled") }
        return String(localized: "Transfer: \(transferName)")
    }

    /// "Split", "To Unassigned" or the category's name, for the chip.
    private func categoryLabel(_ t: JSON) -> String? {
        let splits = t.rows("splits")
        if splits.count > 1 { return String(localized: "category.split", defaultValue: "Split", comment: "In place of a category: the transaction is split.") }
        if let first = splits.first, store.budget.map({ Uncategorized(budget: $0).unassigned(t, first) }) == true {
            return String(localized: "To Unassigned")
        }
        return splits.first.flatMap { store.budget?.row("categories", id: $0.text("categoryId"))?.text("name") }
    }

    /// "Due today", "Tomorrow", or the date, as a reminders list words it.
    private func when(_ next: String, today: String, due: Bool) -> String {
        if next == today { return String(localized: "Due today") }
        if due { return String(localized: "Due \(Money.date(next))") }
        return next == Dates.addDays(today, 1) ? String(localized: "Tomorrow") : Money.date(next)
    }

    private var name: String {
        let t = schedule["transaction"]
        if !t.text("payee").isEmpty { return t.text("payee") }
        guard let account = store.budget?.row("accounts", id: t.text("transferAccountId"))?.text("name") else {
            return String(localized: "scheduled transaction")
        }
        return String(localized: "Transfer: \(account)")
    }
}

/// An account's balances above its transactions: working balance (and a card's credit left), cleared and uncleared, and its actions.
private struct AccountSummary: View {
    @Environment(BudgetStore.self) private var store
    var account: JSON
    var reconcile: () -> Void
    var edit: () -> Void
    var pay: () -> Void
    var loan: () -> Void
    var record: () -> Void
    var importFile: () -> Void

    var body: some View {
        let currency = store.currency
        let total = store.summary?.rows("accounts").first { $0.text("id") == account.text("id") }
        let balance = total?.long("balance") ?? 0
        VStack(alignment: .leading, spacing: 12) {
            // The whole name, which the bar may have to cut short, over the kind of account it is.
            VStack(alignment: .leading, spacing: 1) {
                Text(account.text("name")).font(.headline).lineLimit(2)
                Text(AccountTypes.typeLabel(account)).font(.subheadline).foregroundStyle(Color.secondary)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text("Working balance").font(.footnote).foregroundStyle(Color.secondary)
                Text(money(balance, currency)).font(.system(.title, weight: .heavy)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.6)
                    .foregroundStyle(balance < 0 ? Color.urNegative : .primary)
                // A card with a limit: what can still be spent on it.
                if total != nil, let left = AccountTypes.creditLeft(account, balance: balance) {
                    Text("Credit left: \(money(left, currency))").font(.footnote).monospacedDigit()
                        .foregroundStyle(left < 0 ? Color.urNegative : Color.secondary)
                }
            }
            HStack(spacing: 24) {
                Figure(label: String(localized: "Cleared"), value: money(total?.long("cleared") ?? 0, currency))
                Figure(label: String(localized: "Uncleared"), value: money(total?.long("uncleared") ?? 0, currency))
            }
            if account.text("kind") == "credit" && !account.flag("archived") {
                Button(action: pay) { Label("Make a payment", systemImage: "creditcard").frame(maxWidth: .infinity) }
                    .buttonStyle(.borderedProminent)
            }
            if hasLoan(balance) {
                RegisterLoanCard(account: account, balance: balance, details: loan, record: record)
            }
            HStack(spacing: 8) {
                Button(action: reconcile) { action("Reconcile", "lock") }
                    .disabled(total == nil || account.flag("archived"))
                Button(action: importFile) { action("Import", "square.and.arrow.down") }
                    .disabled(account.flag("archived"))
                Button(action: edit) { action("Edit", "pencil") }
                    .accessibilityLabel("Edit account")
            }
            .buttonStyle(.plain)
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.cardBackground, in: RoundedRectangle(cornerRadius: 18, style: .continuous))
    }

    /// One of the card's actions: an outlined capsule, its symbol beside its name, as on Android.
    private func action(_ title: LocalizedStringKey, _ symbol: String) -> some View {
        HStack(spacing: 5) {
            Image(systemName: symbol).font(.footnote.weight(.semibold))
            Text(title).font(.subheadline.weight(.semibold)).lineLimit(1).minimumScaleFactor(0.8)
        }
        .foregroundStyle(Color.primary)
        .frame(maxWidth: .infinity, minHeight: 40)
        .overlay { Capsule().strokeBorder(Color.urHairline, lineWidth: 1) }
        .contentShape(Capsule())
    }

    /// A tracking debt, or any account with loan details saved (Planning.tsx's hasLoan).
    private func hasLoan(_ balance: Int64) -> Bool {
        let loans = Set(store.budget?.rows("loans").map { $0.text("accountId") } ?? [])
        let type = AccountTypes.infer(account, balance: balance)
        return loans.contains(account.text("id")) || account.text("kind") == "tracking" && AccountTypes.isLiability(type)
    }
}

/// Where a loan stands, in its register's card (Android's LoanHeader): what's owed, the rate and
/// payment, when it's paid off and the interest still to pay, with Record payment and its details
/// and planner. A loan account without details asks for them instead.
private struct RegisterLoanCard: View {
    @Environment(BudgetStore.self) private var store
    var account: JSON
    var balance: Int64
    var details: () -> Void
    var record: () -> Void
    /// When it's paid off and the interest on the way, kept per loan: the card opens on them, and
    /// after a change rolls to the new ones rather than blanking to "—" each time.
    @State private var projection = Loaded<JSON?>()

    private var accountId: String { account.text("id") }
    private var terms: JSON? { store.budget?.rows("loans").first { $0.text("accountId") == accountId } }
    private var owed: Int64 { max(0, -balance) }
    private var archived: Bool { account.flag("archived") }
    private var type: String { AccountTypes.infer(account, balance: balance) }
    /// What the projection is worked out from: a change to any of it asks again.
    private var key: String { "\(owed)|\(terms.map { "\($0)" } ?? "")|\(store.version)" }

    var body: some View {
        if let terms {
            facts(terms)
        } else if account.text("kind") == "tracking" && LoanMath.isLoanType(type) && !archived {
            prompt
        }
    }

    private func facts(_ terms: JSON) -> some View {
        let currency = store.currency
        let month = String(Dates.today.prefix(7))
        let plan = projection.value ?? nil
        let payoff = owed == 0 ? String(localized: "Paid off") : plan.map { Dates.shortMonthLabel(String($0.text("payoffDate").prefix(7))) } ?? "—"
        let interest = owed == 0 ? money(0, currency) : plan.map { money($0.long("totalInterest"), currency) } ?? "—"
        return VStack(alignment: .leading, spacing: 12) {
            Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 12) {
                GridRow {
                    Figure(label: String(localized: "Owed"), value: money(owed, currency))
                    Figure(label: String(localized: "Rate"), value: "\(LoanMath.rateText(LoanMath.rateIn(terms, month: month), decimal: Money.decimalMark()))%")
                    Figure(label: String(localized: "Payment"), value: money(terms.long("monthlyPayment"), currency))
                }
                GridRow {
                    Figure(label: String(localized: "Paid off"), value: payoff)
                    Figure(label: String(localized: "Interest to pay"), value: interest).gridCellColumns(2)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentTransition(.numericText())
            .accessibilityElement(children: .combine)
            if owed > 0 && !archived {
                Button(action: record) { Label("Record payment", systemImage: "banknote").frame(maxWidth: .infinity) }
                    .buttonStyle(.borderedProminent)
            }
            Button(action: details) { Label("Loan details & payoff", systemImage: "percent").frame(maxWidth: .infinity) }
                .buttonStyle(.bordered)
            if owed > 0 && !archived {
                Text(charges(terms)).font(.footnote).foregroundStyle(Color.secondary)
            }
        }
        .padding(14)
        .background(Color.groupedBackground, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
        .loadPage("register.loan", scope: accountId, version: DayVersion(key), into: $projection) { await project(terms) }
    }

    /// What recording a payment adds to the loan.
    private func charges(_ terms: JSON) -> String {
        guard terms.long("monthlyFees") > 0 else { return String(localized: "Interest is added to the loan with the first payment each month.") }
        return type == "mortgage" ? String(localized: "Interest and escrow are added to the loan with the first payment each month.")
            : String(localized: "Interest and fees are added to the loan with the first payment each month.")
    }

    private var prompt: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .top, spacing: 12) {
                Image(systemName: "building.columns").foregroundStyle(Color.urAccent).font(.body.weight(.semibold))
                VStack(alignment: .leading, spacing: 2) {
                    Text("When will it be paid off?").font(.subheadline.weight(.semibold))
                    Text("Add the interest rate and monthly payment to see the payoff date and the interest left to pay.")
                        .font(.footnote).foregroundStyle(Color.secondary)
                }
            }
            Button(action: details) { Label("Add loan details", systemImage: "plus").frame(maxWidth: .infinity) }
                .buttonStyle(.bordered)
        }
        .padding(14)
        .background(Color.groupedBackground, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
    }

    /// When it's paid off at its payment, and the interest on the way, from the shared engine.
    private func project(_ terms: JSON) async -> JSON? {
        guard owed > 0, let budget = store.budget else { return nil }
        let id = accountId
        let today = Dates.today
        let start = await Task.detached(priority: .utility) { LoanMath.nextPayment(budget, accountId: id, today: today) }.value
        return try? await store.planningPure("loanProjection", ["balance": .int(owed), "terms": terms, "start": .string(start)])
    }
}

/// A payee or memo for every selected transaction.
private struct BulkTextRequest: Identifiable {
    var operation: String
    var id: String { operation }
}

private struct BulkTextSheet: View {
    var request: BulkTextRequest
    var count: Int
    var apply: (String) async throws -> Void
    @State private var value = ""

    var body: some View {
        FormSheet(title: request.operation == "payee" ? String(localized: "Change payee") : String(localized: "Change memo"),
                  confirm: String(localized: "Apply"),
                  enabled: request.operation == "memo" || !value.trimmingCharacters(in: .whitespaces).isEmpty) {
            try await apply(value.trimmingCharacters(in: .whitespaces))
        } content: {
            Section {
                TextField(request.operation == "payee" ? "Payee" : "Memo", text: $value)
            } footer: {
                // One selected transaction reads "Applies to the selected transaction. …" (the singular form).
                Text("Applies to all \(count) selected transactions. You can undo it.")
            }
        }
        .sheetDetents([.medium])
    }
}

/// Filters a menu can't hold: an amount range (outflows and inflows alike) and a custom date range.
private struct RegisterFiltersSheet: View {
    @Environment(\.dismiss) private var dismiss
    @Binding var minimum: String
    @Binding var maximum: String
    @Binding var from: String
    @Binding var through: String
    @State private var custom = false

    var body: some View {
        NavigationStack {
            CompactForm {
                Section {
                    AmountField(title: String(localized: "At least"), text: $minimum)
                    AmountField(title: String(localized: "At most"), text: $maximum)
                } header: {
                    Text("Amount")
                } footer: {
                    Text("Amounts match outflows and inflows alike.")
                }
                Section("Dates") {
                    Toggle("Custom range", isOn: $custom.animation())
                    if custom {
                        DayPicker(title: String(localized: "From"), iso: Binding(get: { from.isEmpty ? Dates.addDays(Dates.today, -30) : from }, set: { from = $0 }))
                        DayPicker(title: String(localized: "Through"), iso: Binding(get: { through.isEmpty ? Dates.today : through }, set: { through = $0 }))
                    }
                }
                Section {
                    Button("Clear these filters", role: .destructive) {
                        minimum = ""; maximum = ""; from = ""; through = ""; custom = false
                    }
                }
            }
            .navigationTitle("Filters")
            .inlineTitle()
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { finish() } } }
        }
        .sheetDetents([.medium, .large])
        .onAppear { custom = !from.isEmpty || !through.isEmpty }
    }

    private func finish() {
        if custom {
            if from.isEmpty { from = Dates.addDays(Dates.today, -30) }
            if through.isEmpty { through = Dates.today }
            if from > through { (from, through) = (through, from) }
        }
        dismiss()
    }
}

/// An icon over a short title, for a row of equal buttons.
struct StackedLabelStyle: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        VStack(spacing: 3) {
            configuration.icon.font(.body).frame(height: 22)
            configuration.title.font(.caption2.weight(.semibold)).lineLimit(1).minimumScaleFactor(0.8)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 2)
        .contentShape(Rectangle())
    }
}

/// The Transactions tab. On a wide window a transaction opens beside the register, which stays in
/// use: another row takes its place (asking first if what's typed would be lost), and Cancel or
/// Save leaves the list on its own again.
struct RegisterTab: View {
    var target: RegisterTarget
    @Environment(\.fold) private var fold
    @State private var span = WindowSpan()
    @State private var pane = EditorPane()

    var body: some View {
        // By the window's width, or by a fold: the register ends where it runs and the form takes the far side.
        let split = WideLayout.split(.register, span: span, fold: fold)
        ListDetail(split: split) {
            NavigationStack { TransactionsList(target: target) }
                .environment(\.editorPane, split == nil ? nil : pane)
        } detail: {
            FarSide(pane: pane) {
                PaneHint(title: "No transaction open", detail: "Tap one in the list to see or change it here.", symbol: "list.bullet.rectangle")
            }
        }
        .measuringSpan($span)
        .belowTopTabs(split != nil && split?.hinge != true)
        .guarding(pane, shown: split != nil)
    }
}
