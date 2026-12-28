import SwiftUI
import UniformTypeIdentifiers

/// One transaction as the register draws it: everything formatted once, off the main thread.
struct TransactionLine: Identifiable, Equatable, Sendable {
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
    /// One ordinary line, which a category can be given from the list. A transfer or a split is
    /// categorized in its form: the engine gives a category in bulk only to ordinary, unsplit lines.
    var categorizable = true
    /// A split's lines as this register shows each, for a match on some of them (Request 57).
    /// Empty for a single line.
    var parts: [Part] = []
    /// The legs this row stands for when a match narrowed it to some of a movement's legs (their
    /// split indexes): its cleared mark is theirs alone (Request 57, check S02). Empty otherwise.
    var legs: [Int] = []

    struct Part: Sendable, Equatable {
        var chip: Chip
        /// A leg reaching this account from a split elsewhere: its own amount on this side, memo,
        /// flag and clearing.
        var leg: Leg?
    }
    struct Leg: Sendable, Equatable { var amount: Int64; var memo: String; var flag: String; var cleared: String }

    /// The row as a match on `ordinals` of its lines shows it (register-contract.md section 2): a
    /// movement's matched legs alone, as "Reserve" in Savings shows the 30 leg of a movement of
    /// 50, or a receipt's matched lines in its chips. All of them matched, or none known: as it is.
    func narrowed(to ordinals: [Int], currency: String) -> TransactionLine {
        let legs = parts.indices.filter { parts[$0].leg != nil }
        let side = legs.isEmpty ? Array(parts.indices) : legs
        let picked = side.filter(ordinals.contains)
        guard !picked.isEmpty, picked.count < side.count else { return self }
        var line = self
        let back = chips.filter(\.positive)
        if !legs.isEmpty {
            let matched = picked.compactMap { parts[$0].leg }
            line.amount = matched.reduce(0) { $0 + $1.amount }
            line.amountText = Money.plus(line.amount, currency: currency)
            line.memo = matched.first { !$0.memo.isEmpty }?.memo ?? memo
            line.flag = matched[0].flag
            line.cleared = matched[0].cleared
            line.legs = picked
            line.chips = picked.prefix(2).map { parts[$0].chip }
        } else {
            // The lines that matched, then how many others the receipt has.
            line.chips = picked.prefix(2).map { parts[$0].chip }
            let rest = side.count - min(2, picked.count)
            if rest > 0 { line.chips.append(.init(text: AppLanguage.leftToRight("+\(rest)"), attention: false)) }
        }
        line.chips += back
        return line
    }
}

/// A row belongs to exactly one immutable snapshot and account. SwiftUI can ask for all
/// identities, select rows and export IDs without resolving the display strings for each one.
struct RegisterRow: Identifiable, Equatable, Sendable {
    fileprivate let display: RegisterDisplay
    fileprivate let offset: Int
    fileprivate let ordinals: [Int]?

    private var entry: RegisterIndex.Entry { display.index.entries[offset] }
    var id: String { entry.id }
    var date: String { entry.date }
    var approved: Bool { entry.approved }
    var reimbursable: Bool { entry.reimbursed != nil }
    var amount: Int64 { ordinals == nil ? entry.amount(for: display.account) : formatted.amount }
    var formatted: TransactionLine {
        let line = display.format(entry)
        guard let ordinals else { return line }
        return line.narrowed(to: ordinals, currency: display.currency)
    }

    static func == (lhs: Self, rhs: Self) -> Bool {
        lhs.display === rhs.display && lhs.offset == rhs.offset && lhs.ordinals == rhs.ordinals
    }
}

struct DaySection: Identifiable, Equatable, Sendable {
    var id: String
    var monthFirst: Bool
    var label: String { id == "all" ? "" : Dates.dayLabel(id, monthFirst: monthFirst) }
    var lines: [RegisterRow]
}

fileprivate final class RegisterDisplay: Sendable {
    let index: RegisterIndex
    let account: String
    let today: String
    let currency: String
    let accounts: [String: JSON]
    let uncategorized: Uncategorized
    let subcategories: SubcategoryIndex

    init(index: RegisterIndex, account: String, budget: JSON, today: String) {
        self.index = index
        self.account = account
        self.today = today
        currency = budget.text("currency")
        accounts = Dictionary(budget.rows("accounts").map { ($0.text("id"), $0) }, uniquingKeysWith: { _, last in last })
        uncategorized = Uncategorized(budget: budget)
        subcategories = SubcategoryIndex(budget: budget)
    }

    private func splitName(_ t: JSON, _ part: JSON) -> String {
        if !part.text("transferAccountId").isEmpty { return String(localized: "Transfer") }
        if uncategorized.unassigned(t, part) { return String(localized: "Unassigned") }
        return subcategories.lineName(transaction: t, line: part) ?? String(localized: "Uncategorized")
    }

    func format(_ entry: RegisterIndex.Entry) -> TransactionLine {
        let t = entry.transaction
        let amount = entry.amount(for: account)
        let transferId = t.text("transferAccountId")
        // Seen from the receiving account, a transfer shows its own side's memo (and its flag,
        // which the entry keeps for each of its accounts).
        let reverse = !account.isEmpty && transferId == account
        let other = reverse ? t.text("accountId") : transferId
        let otherAccount = accounts[other]
        let splits = t.rows("splits")
        var chips: [TransactionLine.Chip] = []
        // Each line as this side shows it, for a match on some of them (Request 57).
        let receiving = !account.isEmpty && account != t.text("accountId")
        let parts: [TransactionLine.Part] = splits.count < 2 ? [] : splits.enumerated().map { i, part in
            let needs = entry.needsCategory.contains(i)
            let chip = TransactionLine.Chip(text: "\(needs ? String(localized: "Needs a category") : splitName(t, part)) \(money(part.long("amount"), currency))", attention: needs)
            guard receiving, part.text("transferAccountId") == account else { return .init(chip: chip) }
            let source = part["transferSource"]
            return .init(chip: chip, leg: .init(amount: -part.long("amount"), memo: source.text("memo"), flag: source.text("flag_color"),
                                                cleared: part.text("transferStatus", "uncleared")))
        }
        if splits.count > 1 {
            chips = parts.prefix(2).map(\.chip)
            if splits.count > 2 { chips.append(.init(text: AppLanguage.leftToRight("+\(splits.count - 2)"), attention: false)) }
        } else if entry.needsCategory.contains(0) {
            chips = [.init(text: String(localized: "Needs a category"), attention: true)]
        } else if let first = splits.first {
            if uncategorized.unassigned(t, first) { chips = [.init(text: String(localized: "Unassigned"), attention: false)] }
            else if !first.text("categoryId").isEmpty { chips = [.init(text: subcategories.lineName(transaction: t, line: first) ?? String(localized: "Category"), attention: false)] }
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
            amount: amount, amountText: Money.plus(amount, currency: currency), chips: chips,
            accountName: account.isEmpty ? accounts[t.text("accountId")]?.text("name") ?? "" : "",
            memo: registerMemo(t, account: account),
            cleared: statuses.first ?? entry.status, future: entry.date > today,
            flag: entry.flag(for: account), approved: entry.approved, reimbursable: entry.reimbursed != nil,
            categorizable: transferId.isEmpty && splits.count == 1 && splits[0].text("transferAccountId").isEmpty, parts: parts)
    }
}

/// Lines in day sections when sorted by date; one section of them otherwise.
private func registerSections(_ lines: [RegisterRow], order: String, monthFirst: Bool) -> [DaySection] {
    guard order == "newest" || order == "oldest" else { return [DaySection(id: "all", monthFirst: monthFirst, lines: lines)] }
    var sections: [DaySection] = []
    for line in lines {
        if sections.last?.id == line.date { sections[sections.count - 1].lines.append(line) }
        else { sections.append(DaySection(id: line.date, monthFirst: monthFirst, lines: [line])) }
    }
    return sections
}

/// The presentation context is shared across filters. Each result keeps only the positions
/// and matched split ordinals it needs. Dates and amounts are formatted in the list window.
struct RegisterBase: Sendable {
    private let display: RegisterDisplay
    private let monthFirst: Bool
    let count: Int

    init(index: RegisterIndex, account: String, budget: JSON, today: String) {
        display = RegisterDisplay(index: index, account: account, budget: budget, today: today)
        count = account.isEmpty ? index.entries.count : index.entries.lazy.filter { $0.accountAmounts[account] != nil }.count
        monthFirst = budget.text("dateFormat") == "mdy"
    }

    func shown(_ filter: RegisterIndex.Filter, schedules: [JSON]) -> RegisterShown {
        let index = display.index
        let matched = filter.matched
        let picked = index.positions(filter).compactMap { offset -> RegisterRow? in
            let entry = index.entries[offset]
            guard display.account.isEmpty || filter.account == display.account || entry.accountAmounts[display.account] != nil else { return nil }
            let ordinals = matched?.lines[entry.id] ?? filter.focus[entry.id]
            return RegisterRow(display: display, offset: offset, ordinals: ordinals)
        }
        // The schedules the matcher found (their next payment), or all of them with no filter.
        let listed = matched.map { matched in schedules.filter { matched.schedules.contains($0.text("id")) } } ?? schedules
        // Search's ids that the budget no longer has.
        let missing = filter.scope.map { scope in scope.count - index.entries.lazy.filter { scope.contains($0.id) }.count } ?? 0
        return RegisterShown(sections: registerSections(picked, order: filter.order, monthFirst: monthFirst),
                             awaiting: index.awaitingApproval(filter.account), schedules: listed, missing: missing)
    }
}

/// What the register shows for a filter: its rows, how many of the account's wait for approval,
/// and the schedules above them, all from one snapshot, so a schedule entered leaves as its
/// transaction arrives and the notice changes with the rows.
struct RegisterShown: SnapshotBackedPage {
    var sections: [DaySection]
    var awaiting: Int
    var schedules: [JSON]
    /// How many of search's ids the budget no longer has (Request 57).
    var missing = 0
}

/// What a register last showed, kept beside the page and not observed (nothing is drawn again as
/// it's kept). Where another filter's rows aren't in hand as it's chosen (a very long register's
/// are picked off the main thread; the budget may have just changed), these stay on screen until
/// they arrive, rather than the list emptying for a moment and going back to its top.
@MainActor private final class RegisterStandIn {
    private var owner: String?
    private var shown: RegisterShown?

    func keep(_ shown: RegisterShown?, owner: String?) {
        guard let shown else { return }
        self.shown = shown
        self.owner = owner
    }

    /// The rows to hold for a budget, if the last it showed were its own and there were any: an
    /// empty register's words ("No matches") aren't said of rows still on their way.
    func rows(for owner: String?) -> RegisterShown? {
        guard let shown, owner == self.owner, shown.sections.contains(where: { !$0.lines.isEmpty }) else { return nil }
        return shown
    }
}

extension TransactionsList {
    static let page = "register"

    /// The most rows a register picks and orders for a filter as the filter changes, in the same
    /// pass that draws them. That reads every row (a search looks through each one's text),
    /// sorts them and groups them by day, so it takes longer the longer the register: quick for
    /// the few thousand rows of a budget kept for years, but tens of thousands would hold the
    /// main thread at every key of a search. Longer registers work it out off the main thread
    /// (`load`), and the rows on screen stay until theirs arrive (`RegisterStandIn`).
    nonisolated static let mostRowsPickedAtOnce = 5_000

    nonisolated static func picksAtOnce(rows: Int) -> Bool { rows <= mostRowsPickedAtOnce }

    /// The selected transactions that a register still lists. A search that hides some of them
    /// (or a change that takes them away) lets them go, so the count, the total and the actions
    /// offered are of the very rows the actions then touch.
    nonisolated static func selection(_ selected: Set<String>, among listed: some Sequence<String>) -> Set<String> {
        var kept: Set<String> = []
        for id in listed where selected.contains(id) {
            kept.insert(id)
            if kept.count == selected.count { break }
        }
        return kept
    }

    /// The base for an account's register at the budget's snapshot, kept for every register on
    /// it (the index under it is shared by all accounts').
    @MainActor fileprivate static func base(_ store: BudgetStore, account: String) async -> RegisterBase? {
        guard let budget = store.budget else { return nil }
        // Its lines say which are in the future, so the day is part of what they're of.
        let keep = PageKeep.shared, owner = store.pageOwner, version = DayVersion(store.version)
        // A held page stays within its amount privacy scope.
        let hidden = AmountPrivacy.shared.hidden, scope = AmountPrivacy.scope(account, hidden: hidden)
        if let kept: PageKeep.Kept<RegisterBase> = keep.kept("register.base", scope: scope, owner: owner), kept.version == AnyHashable(version) {
            return kept.value
        }
        let kept: PageKeep.Kept<RegisterIndex>? = keep.kept("register.index", scope: "", owner: owner)
        let held = kept?.version == AnyHashable(version) ? kept?.value : nil
        let today = version.today
        // The money-back and needs-a-category marks, the engine's reads of the store's copy.
        let reads = held == nil ? await RegisterIndex.Reads.load(store, budget: budget) : RegisterIndex.Reads()
        let built = await Task.detached(priority: .userInitiated) { () -> (RegisterIndex, RegisterBase) in
            let index = held ?? RegisterIndex(budget: budget, reads: reads)
            return (index, RegisterBase(index: index, account: account, budget: budget, today: today))
        }.value
        // An old worker must not evict a newer index when it finishes late.
        guard !Task.isCancelled, owner == store.pageOwner, version == DayVersion(store.version) else { return built.1 }
        keep.keep("register.index", scope: "", version: version, owner: owner, built.0, onlyThisVersion: true)
        // The setting changed during the build. Skip caching the presentation.
        guard hidden == AmountPrivacy.shared.hidden else { return built.1 }
        keep.keep("register.base", scope: scope, version: version, owner: owner, built.1, onlyThisVersion: true)
        return built.1
    }

    /// A filter's rows at the budget's snapshot, where its base is in hand and the register is
    /// short enough to work them out as the filter changes (`mostRowsPickedAtOnce`).
    @MainActor fileprivate static func instant(_ store: BudgetStore, _ filter: RegisterIndex.Filter, schedules: [JSON]) -> RegisterShown? {
        guard let kept: PageKeep.Kept<RegisterBase> = PageKeep.shared.kept("register.base", scope: AmountPrivacy.scope(filter.account), owner: store.pageOwner),
              kept.version == AnyHashable(DayVersion(store.version)), picksAtOnce(rows: kept.value.count) else { return nil }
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
/// A schedule's transfer and Forecast's rows with no payee are named the same way.
func transferLabel(amount: Int64, _ account: String?) -> String {
    let name = account ?? String(localized: "Account")
    return amount < 0 ? String(localized: "To: \(name)") : String(localized: "From: \(name)")
}

/// Date range presets, as the desktop's register offers them.
private let datePresets: [(id: String, label: String)] = [
    ("thisMonth", String(localized: "This month")), ("lastMonth", String(localized: "Last month")),
    ("last3", String(localized: "Last 3 months")), ("last6", String(localized: "Last 6 months")),
    ("last12", String(localized: "Last 12 months")), ("ytd", String(localized: "Year to date")), ("lastYear", String(localized: "Last year")),
]


/// The filter line's dates, in the budget's date format as the reports and the rest of the app
/// write them ("12/01/2026 – 12/31/2026").
func dateRangeLabel(_ from: String, _ through: String) -> String {
    switch (from.isEmpty, through.isEmpty) {
    case (true, true): return String(localized: "Any date")
    case (false, false): return "\(Money.date(from)) – \(Money.date(through))"
    case (false, true): return String(localized: "From \(Money.date(from))")
    case (true, false): return String(localized: "Through \(Money.date(through))")
    }
}

private func bulkAction(_ ids: Set<String>, _ operation: String, _ value: String, _ account: String, subcategory: String? = nil) -> JSON {
    var action: JSON = ["type": "bulk", "ids": JSON(Array(ids)), "operation": .string(operation), "value": .string(value), "accountId": .string(account.isEmpty ? "all" : account)]
    if let subcategory { action["subcategoryId"] = .string(subcategory) }
    return action
}

/// Whether every transaction in `ids` can take a subcategory with bulk categorize: unsplit, no transfer, from a budget account.
func bulkTakesChild(_ budget: JSON, _ ids: Set<String>) -> Bool {
    guard !ids.isEmpty else { return false }
    let index = SubcategoryIndex(budget: budget)
    let chosen = budget.rows("transactions").filter { ids.contains($0.text("id")) }
    return chosen.count == ids.count && chosen.allSatisfy { t in
        let splits = t.rows("splits")
        return t.text("transferAccountId").isEmpty && splits.count == 1 && splits[0].text("transferAccountId").isEmpty
            && index.carries(account: t.text("accountId"), transfer: nil)
    }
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
    @Environment(\.dynamicTypeSize) private var typeSize
    var target: RegisterTarget

    @State private var search = ""
    @State private var query = ""
    @State private var status = ""
    @State private var flag = ""
    @State private var category: String
    /// Which of that category's lines (a report's subcategory choice, or a saved view's), kept with the
    /// category it's of: another category chosen here leaves it behind.
    @State private var subcategoryFor: String
    @State private var from: String
    @State private var through: String
    @State private var order = "newest"
    /// The rows for the filter in force, with the approvals notice and schedules that go with them
    /// (`RegisterShown`). Kept per filter, so the register opens on them; another filter's rows
    /// never stand in for these.
    @State private var shown = Loaded<RegisterShown>()
    /// The rows it showed last, which stay while another filter's are on their way (`RegisterStandIn`).
    @State private var standIn = RegisterStandIn()
    /// The Scheduled band's next 30 days, as the engine counts them (`schedulesSummary`).
    @State private var scheduled = Loaded<JSON>()
    /// The shared matcher's answer for the filters in force (Request 57, RegisterMatching.swift).
    @State private var match = RegisterMatch()
    /// The matches are taking a moment: loading's and stale's words show.
    @State private var matchSlow = false
    /// For a moment once the last transaction waiting is approved, the notice says so before it goes.
    @State private var allApproved = false
    /// How many of the rows the list holds: the first screenfuls as the register first shows, then
    /// more as they're scrolled to (`RegisterWindow`).
    @State private var window = RegisterWindow()
    @State private var selecting = false
    @State private var selected: Set<String> = []
    @State private var editing: TransactionEditorRequest?
    @State private var accountForm: AccountFormRequest?
    @State private var reconciling: JSON?
    @State private var bulkCategory = false
    @State private var categorizing: String?
    @State private var bulkText: BulkTextRequest?
    @State private var moreFilters = false
    @State private var addShrink = AddButtonShrink()
    @State private var pickingCategory = false
    @State private var minimum = ""
    @State private var maximum = ""
    @State private var confirmDelete = false
    @State private var exportFile: TextFile?
    @State private var exporting = false
    /// Asks before the file leaves while amounts are hidden (AmountPrivacy).
    @State private var realValues: RealValuesRequest?
    @Environment(\.horizontalSizeClass) private var widthClass
    /// The search field, open, where it's opened from the filter menu.
    @State private var searching = false
    @State private var showAllScheduled = false
    /// Whether the schedules atop the register start unfolded: a preference, on unless turned off.
    @State private var scheduledOpen = UserDefaults.standard.object(forKey: "showUpcoming") as? Bool ?? true
    @State private var paying: String?
    /// The spending whose money back is being recorded (ReimburseSheet).
    @State private var reimbursing: String?
    @State private var loanFor: String?
    /// A planned loan payment whose lines to review (LoanReshapeSheet, brief 06).
    @State private var reshaping: LoanReshapeRequest?
    /// A planned loan's estimate to remove: asked first, waived when still needed (brief 06).
    @State private var removingEstimate: LoanEstimateRequest?
    /// A loan whose payment is being recorded, from its register's loan card.
    @State private var recordingLoan: String?
    @State private var editingSchedule: IdentifiedJSON?
    @State private var jump: RegisterTarget?
    @State private var importing = false
    /// An investment account's card opens the Interactive Brokers screen, or a review of its deposits.
    @State private var connectingBroker = false
    /// An investment account's page of performance and holdings, pushed over its register (HoldingsPage.swift).
    @State private var holdingsOpen = false
    /// A savings or certificate account's own page, pushed the same way (DepositPages.swift), and
    /// the form a step on its card opened.
    @State private var depositsOpen = false
    /// What past purchases suggest for the ones that need a category, while only those are listed.
    @State private var suggested = FilingCounts()
    @State private var filing = false
    @State private var depositDesk = DepositDesk()
    @State private var deposits: DepositsRequest?
    /// A positions file or a typed value being brought into an investment account (HoldingsSetup.swift).
    @State private var holdingsSetup = HoldingsSetupState()
    /// "Not now" was answered to the offer to set an investment account up.
    @State private var brokerPromptHidden = UserDefaults.standard.bool(forKey: Investments.promptHiddenKey)
    @State private var asking: AssistantRequest?
    /// On a wide window, where a transaction opens beside this list (the Transactions tab's pane).
    @Environment(\.editorPane) private var pane
    /// The transactions a card of the assistant asked to see: the list shows them alone, as a
    /// filter that Clear takes off.
    @State private var only: Set<String>
    /// The dates' rule, kept as chosen (a preset's key, "custom" or "all"), never guessed from the dates.
    @State private var datePreset: String
    /// The budget's saved views (SavedViews), and the one this register was opened on.
    @State private var savedViews: SavedViewsModel
    /// Search's repair (`RegisterTarget.repair`) was asked for: once.
    @State private var askedRepair = false
    @Environment(\.scenePhase) private var scenePhase
    @Environment(\.searchHost) private var searchHost

    /// The stack's tab when this register is a tab's root (the Transactions tab); nil when it's
    /// pushed on the tab in use. Search's results push above it either way (Request 57, S12).
    var searchTab: AppTab?

    init(target: RegisterTarget, searchTab: AppTab? = nil) {
        self.target = target
        self.searchTab = searchTab
        _category = State(initialValue: target.category)
        _subcategoryFor = State(initialValue: RegisterIndex.pair(target.view?.state.category ?? target.category, target.view?.state.subcategory ?? target.subcategory))
        _from = State(initialValue: target.from)
        _through = State(initialValue: target.through)
        _only = State(initialValue: Set(target.only))
        _search = State(initialValue: target.search)
        // A register opened on a search (a report's payee) lists what it found from the start,
        // not everything in the range first.
        _query = State(initialValue: target.search)
        _datePreset = State(initialValue: target.from.isEmpty && target.through.isEmpty ? "all" : "custom")
        _savedViews = State(initialValue: SavedViewsModel(current: target.view?.id))
        // Search's register (Request 57) starts on its status or flag.
        if !target.status.isEmpty { _status = State(initialValue: target.status) }
        if !target.flag.isEmpty { _flag = State(initialValue: target.flag) }
        // A saved view opened from another register starts this one on it.
        if let view = target.view?.state {
            _status = State(initialValue: view.status); _flag = State(initialValue: view.flag); _category = State(initialValue: view.category)
            _datePreset = State(initialValue: view.preset); _from = State(initialValue: view.from); _through = State(initialValue: view.through)
            _minimum = State(initialValue: view.minimum.map { Money.editable($0) } ?? ""); _maximum = State(initialValue: view.maximum.map { Money.editable($0) } ?? "")
            _order = State(initialValue: view.order); _search = State(initialValue: view.search); _query = State(initialValue: view.search)
        }
    }

    /// Where saved views are kept: this budget's, for the signed-in profile (none until that's known).
    private var viewScope: SavedViews.Scope? {
        guard let budget = store.budgetKey, let profile = SavedViews.profile(of: sync.status) else { return nil }
        return SavedViews.Scope(profile: profile, budget: budget)
    }
    /// The register's filters as a view keeps them.
    private var viewState: SavedViews.State {
        SavedViews.State(account: target.account, search: search, status: status, flag: flag, category: category, preset: datePreset,
                         from: from, through: through, minimum: minimum.isEmpty ? nil : try? Money.parse(minimum),
                         maximum: maximum.isEmpty ? nil : try? Money.parse(maximum), order: order, subcategory: subcategory)
    }
    /// The subcategory choice while the register shows the category it was made for.
    private var subcategory: String {
        let child = String(subcategoryFor.split(separator: "\u{0}", omittingEmptySubsequences: false).last ?? "")
        return !category.isEmpty && RegisterIndex.pair(category, child) == subcategoryFor ? child : ""
    }
    /// A view's filters, here, or on another account's register.
    private func applyView(_ id: String, _ view: SavedViews.State) {
        guard view.account == target.account else {
            jump = RegisterTarget(account: view.account, view: .init(id: id, state: view))
            return
        }
        status = view.status; flag = view.flag; category = view.category; order = view.order
        subcategoryFor = RegisterIndex.pair(view.category, view.subcategory)
        datePreset = view.preset; from = view.from; through = view.through
        minimum = view.minimum.map { Money.editable($0) } ?? ""; maximum = view.maximum.map { Money.editable($0) } ?? ""
        search = view.search; only = []
        if !view.search.isEmpty { searching = true }
    }
    /// A preset (this month, the last 3 months) moves on with the date.
    private func rollDates() {
        guard SavedViews.relative(datePreset) else { return }
        let (a, b) = SavedViews.range(datePreset)
        if a != from || b != through { from = a; through = b }
    }

    /// Lists rows down to search's focus and brings it into view, once its rows are in hand.
    private func focus(_ proxy: ScrollViewProxy) async {
        guard !target.focus.isEmpty, let sections else { return }
        guard let index = sections.flatMap(\.lines).firstIndex(where: { $0.id == target.focus }) else { return }
        window.reach(index + 1)
        try? await Task.sleep(for: .milliseconds(150))
        proxy.scrollTo(target.focus, anchor: .center)
    }

    private var filter: RegisterIndex.Filter {
        let low = minimum.isEmpty ? nil : try? Money.parse(minimum)
        let high = maximum.isEmpty ? nil : try? Money.parse(maximum)
        var filter = RegisterIndex.Filter(account: target.account, status: status, category: category, flag: flag, from: from, through: through,
                                          minimum: low, maximum: high,
                                          invalidAmount: !minimum.isEmpty && low == nil || !maximum.isEmpty && high == nil,
                                          search: query, order: order, only: only, scope: target.scope.map(Set.init), subcategory: subcategory)
        if !target.chips.isEmpty { filter.terms = target.chips.compactMap(\.registerTerm) }
        filter.focus = RegisterIndex.Filter.focusLines(target.focus, target.focusLines)
        filter.matched = match.matched(RegisterMatchQuery.make(filter))
        return filter
    }

    /// The filters as the shared matcher reads them (Request 57); nil: every row, nothing to ask.
    private var matchQuery: RegisterQuery? { RegisterMatchQuery.make(filter) }
    private var matchState: RegisterMatchState { match.state(matchQuery, revision: store.revision) }
    /// What the matcher is asked about: the query, this register's side, the day and the budget's revision.
    private var matchAsk: String {
        (store.pageOwner ?? "") + "|" + (matchQuery.map { RegisterMatched.key($0, account: target.account, today: Dates.today, revision: store.revision) } ?? "")
    }
    private func askMatcher() {
        match.ask(matchQuery, account: target.account, today: Dates.today, owner: store.pageOwner, revision: store.revision)
    }

    /// What search opened this register on that it no longer has (Request 57): its receipt, or
    /// some of its list's ids.
    private var missingLine: String? {
        guard let drawn = shown.value, shown.current, matchState != .loading else { return nil }
        if case .failed = matchState { return nil }
        if !target.focus.isEmpty, !drawn.sections.contains(where: { $0.lines.contains { $0.id == target.focus } }) {
            return String(localized: "This transaction is no longer in this register.")
        }
        guard drawn.missing > 0 else { return nil }
        return String(localized: "\(drawn.missing) of these transactions are no longer in the budget.", locale: .app)
    }

    private var account: JSON? { target.account.isEmpty ? nil : store.budget?.row("accounts", id: target.account) }
    /// The Transactions tab's own register (not an account's or a category's): it has the page's
    /// help and tour.
    private var tabRoot: Bool { target.account.isEmpty && target.category.isEmpty }
    /// A stop of the Transactions page's tour, on the tab's own register.
    private func stop(_ id: String) -> GuideStop? { tabRoot && !selecting ? GuideStop(page: "transactions", id: id) : nil }
    private var sections: [DaySection]? { shown.value?.sections }
    /// The line naming the filters in force, with Clear.
    private var filterLine: String? {
        Self.namesFilters(target, dated: !from.isEmpty || !through.isEmpty, active: activeFilters) ? filterSummary : nil
    }

    /// Whether the register names what narrows it: dates, its own filters, or search's view and
    /// chips (Request 57), which narrow it with none of the register's own filters on.
    nonisolated static func namesFilters(_ target: RegisterTarget, dated: Bool, active: Int) -> Bool {
        dated || active > 0 || target.scope != nil || !target.chips.isEmpty
    }

    private var title: String {
        if let account { return account.text("name") }
        switch category {
        case NeedsCategory: return String(localized: "Uncategorized")
        case Unassigned: return String(localized: "Unassigned")
        case "": return String(localized: "Transactions")
        default:
            return withSubcategory(store.budget?.row("categories", id: category)?.text("name") ?? String(localized: "Category"))
        }
    }

    /// The category's name with the subcategory the register is narrowed to, "Groceries › Fresh
    /// food": the title's, and the filter line's when the category is a filter (an account's
    /// register names it nowhere else).
    private func withSubcategory(_ name: String) -> String {
        switch SubcategoryChoice(key: subcategory) {
        case .all: return name
        case .plain: return subcategoryPath(name, String(localized: "No subcategory"))
        case .child(let id):
            let index = store.subcategories
            return index.get(id).map { subcategoryPath(name, index.displayName($0)) } ?? name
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

    /// On a phone an account's or a category's register keeps its bar's room for its name: its
    /// search is in the filter menu. The tab's own register has its magnifier on the bar, as it
    /// had before Search UrBudget, which is off the bar now (Request 70).
    private var searchInMenu: Bool { widthClass == .compact && !tabRoot }

    /// The title, or how many are selected while selecting.
    private var screenTitle: String {
        selecting ? String(localized: "\(selected.count) selected", locale: .app) : title
    }

    /// What the selected transactions add up to, under their count, as on Android: 0.00 while none
    /// are, so the count stays where it is rather than moving as the line under it comes and goes.
    private var selectionTotal: String {
        guard selecting else { return "" }
        // An edit changed the budget since the matches were read: the total waits for them.
        if matchState == .stale { return matchSlow ? String(localized: "Counting matches…") : "" }
        let total = sections?.lazy.flatMap(\.lines).filter { self.selected.contains($0.id) }.reduce(Int64(0)) { $0 + $1.amount } ?? 0
        return AppLanguage.leftToRight(money(total, store.currency))
    }

    /// The list with its bar, search and selection dock; `body` adds the sheets. In two parts so an
    /// older Xcode (CI's 26.6) type-checks each in reasonable time.
    private var decorated: some View {
        ScrollViewReader { proxy in
            list
                // Search's focus (Request 57): the receipt listed, scrolled to and marked as open is;
                // never selected or opened in an editor.
                .task(id: target.focus.isEmpty ? nil : sections?.count) { await focus(proxy) }
        }
            // Messages stand above a selection's actions, where the tab bar was.
            .toastFloor()
            .barTitle(Text(screenTitle), large: target.account.isEmpty && target.category.isEmpty && !selecting)
            .barSubtitle(selectionTotal)
            .modifier(MenuSearch(text: $search, searching: $searching, inMenu: searchInMenu, prompt: "Payee, category, memo, amount"))
            .toolbar { toolbar }
            // The page's tour, from its help: the tab's own register only.
            .startsGuideTour(tabRoot ? "transactions" : "", prepare: endSelection)
            // The selection's dock stands where a phone's tabs are; tabs along the top or the side stay.
            .tabBarHidden(selecting && widthClass == .compact)
            .overlay(alignment: .bottomTrailing) { if !selecting { AddTransactionButton(account: target.account, shrink: addShrink, guide: stop("add")) } }
            // What can be done to a selection, each action under its name, where the tabs were:
            // a toolbar would show the symbols alone.
            .bottomBar {
                if selecting {
                    // Beside a form the bar is too narrow for its title, so the count stands here.
                    SelectionDock(caption: widthClass == .compact ? nil
                                  : [screenTitle, selectionTotal].filter { !$0.isEmpty }.joined(separator: " · ")) {
                        selectionActions
                            // Not until the refreshed matches are in (Request 57).
                            .disabled(matchState == .stale)
                    }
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
            .loadPage("register.scheduled", version: DayVersion(store.version), into: $scheduled) {
                try await store.query("schedulesSummary", ["today": .string(Dates.today)])
            }
            .onChange(of: shown.value?.awaiting) { before, now in
                // The last one waiting was just approved: the notice says so for a moment before it goes.
                if (before ?? 0) > 0, now == 0, shown.current { withAnimation(.snappy) { allApproved = true } }
            }
            .onChange(of: shown.stamp) { _, _ in
                standIn.keep(shown.value, owner: store.pageOwner)
                keepSelectionToWhatsListed()
                openLaunchRoute()
            }
            .task {
                // More rows once the first have been drawn.
                await Task.yield()
                window.fill()
            }
            // Another filter's rows start from the top of theirs.
            .onChange(of: filter) { _, _ in window.startOver() }
            // The shared matcher, asked again as the filters, the day or the budget change (Request 57).
            .onChange(of: matchAsk, initial: true) { _, _ in askMatcher() }
            .whenSlow(matchState == .loading || matchState == .stale, $matchSlow)
            .onChange(of: viewScope, initial: true) { _, scope in
                savedViews.use(scope)
                // Opened from search's "Saved views to repair": its alert, once the views are read.
                if let repair = target.repair, scope != nil, !askedRepair {
                    askedRepair = true
                    savedViews.askToRepair(repair)
                }
            }
            // Coming back to the app, and as the day turns while it's open, a preset moves on.
            .onChange(of: scenePhase) { _, phase in if phase == .active { rollDates() } }
            .task { for await _ in NotificationCenter.default.notifications(named: .NSCalendarDayChanged) { rollDates() } }
            .task(id: allApproved) {
                guard allApproved, (try? await Task.sleep(for: .seconds(1.6))) != nil else { return }
                withAnimation(.snappy) { allApproved = false }
            }
    }

    /// The register with the sheets that record or change one thing. Kept apart from `body`, and
    /// `withEditors` from it, so the compiler checks shorter chains (a long one times out on older Xcodes).
    private var withSheets: some View {
        withEditors
            .sheet(item: $reshaping) { LoanReshapeSheet(request: $0) }
            .sheet(item: $removingEstimate) { LoanEstimateSheet(request: $0) }
            .sheet(item: $editingSchedule) { ScheduleEditor(schedule: $0.value) }
            .sheet(isPresented: $importing) { BankFileImportView(account: target.account) }
            .assistant($asking)
            .sheet(item: $accountForm) { AccountForm(request: $0) }
            .sheet(item: Binding(get: { reconciling.map { IdentifiedJSON(value: $0) } }, set: { reconciling = $0?.value })) { ReconcileSheet(account: $0.value) }
    }

    /// The register with its transaction editor and the payment, reimbursement and loan sheets.
    private var withEditors: some View {
        decorated
            .cover(item: $editing) { TransactionEditor(request: $0) }
            .navigationDestination(item: $jump) { TransactionsList(target: $0) }
            .searchResults(searchTab)
            .sheet(item: Binding(get: { paying.map { IdentifiedText(value: $0) } }, set: { paying = $0?.value })) { CardPaymentSheet(accountId: $0.value) }
            .sheet(item: Binding(get: { reimbursing.map { IdentifiedText(value: $0) } }, set: { reimbursing = $0?.value })) { ReimburseSheet(expenseId: $0.value) }
            .sheet(item: Binding(get: { loanFor.map { IdentifiedText(value: $0) } }, set: { loanFor = $0?.value })) { loan in LoanEditor(opening: loan.value, budget: store.budget) }
            .sheet(item: Binding(get: { recordingLoan.map { IdentifiedText(value: $0) } }, set: { recordingLoan = $0?.value })) { loanPayment($0.value) }
    }

    var body: some View {
        withSheets
            .sheet(isPresented: $bulkCategory) {
                NavigationStack {
                    CategoryPicker(title: String(localized: "Categorize \(selected.count)", locale: .app), selected: "",
                                   includeUnassigned: true, includePayment: false,
                                   // Subcategories are offered when every entry chosen can take one.
                                   children: ChildOffer(selected: nil, eligible: store.budget.map { bulkTakesChild($0, selected) } ?? false) { id, child in
                        bulkCategory = false
                        let ids = selected
                        let label = store.subcategories.get(child).map(store.subcategories.pathText) ?? categoryName(id)
                        endSelection()
                        store.workflow(bulkAction(ids, "category", id, target.account, subcategory: child)) {
                            store.showToast(String(localized: "Categorized \(transactionCount(ids.count)) as \(label)."), undo: true)
                        }
                    }) { id in
                        bulkCategory = false
                        onSelection("category", id) { String(localized: "Categorized \($0) as \(categoryName(id)).") }
                    }
                    .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { bulkCategory = false } } }
                }
            }
            .sheet(item: Binding(get: { categorizing.map { IdentifiedText(value: $0) } }, set: { categorizing = $0?.value })) { item in
                NavigationStack {
                    CategoryPicker(title: String(localized: "Category"), selected: "", includeUnassigned: true, includePayment: false) { id in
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
                    CategoryPicker(title: String(localized: "register.showCategory", defaultValue: "Show category", comment: "Shows one category's transactions."), selected: category, includeUnassigned: true) { id in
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
                RegisterFiltersSheet(minimum: $minimum, maximum: $maximum, from: $from, through: $through, preset: $datePreset)
            }
            .savedViewsAlerts(savedViews, budget: store.budget ?? [:], state: viewState, apply: applyView)
            .confirmationDialog("Delete \(transactionCount(selected.count))?", isPresented: $confirmDelete, titleVisibility: .visible) {
                Button("Delete", role: .destructive) { onSelection("delete") { String(localized: "Deleted \($0).") } }
            } message: {
                Text("Both sides of transfers are removed too. You can undo this.")
            }
            .realValuesConfirmation($realValues)
            .fileExporter(isPresented: $exporting, document: exportFile, contentType: .commaSeparatedText, defaultFilename: exportName) { _ in }
    }

    /// A bulk workflow on `ids`; once it's saved, `done` (if any) says what changed, with Undo.
    private func bulk(_ ids: Set<String>, _ operation: String, _ value: String = "", done: String? = nil) {
        Self.bulk(ids, operation, value, account: target.account, in: store, done: done)
    }

    /// As a row does it, which knows its register's account and nothing else of the page.
    fileprivate static func bulk(_ ids: Set<String>, _ operation: String, _ value: String = "", account: String, in store: BudgetStore,
                                 done: String? = nil) {
        store.workflow(bulkAction(ids, operation, value, account)) {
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
        sections?.lazy.flatMap(\.lines).first { $0.id == id }?.formatted.payee ?? String(localized: "the transaction")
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

    /// The Scheduled band: how many there are, what the next 30 days bring in and take out (the
    /// engine's `schedulesSummary`: every occurrence still open, this account's side of each in an
    /// account's register), and a tap folds them away.
    private func scheduledBand(_ schedules: [JSON], currency: String) -> some View {
        let read = scheduled.value
        let side = target.account.isEmpty ? read : read.map { $0.rows("accounts").first { $0.text("accountId") == target.account } ?? [:] }
        let figures = Self.bandFigures(incoming: side?.long("comingIn") ?? 0, outgoing: -(side?.long("goingOut") ?? 0), currency: currency)
        let title = HStack(spacing: 6) {
            Image(systemName: "chevron.right").font(.caption.weight(.bold)).foregroundStyle(Color.secondary)
                .rotationEffect(.degrees(scheduledOpen ? 90 : 0)).flipsForRightToLeftLayoutDirection(true)
            Text("Scheduled · \(schedules.count)").font(.body.weight(.bold)).foregroundStyle(Color.primary)
        }
        let soonText = Text(amounts: String(localized: "30 days: \(Self.bandLine(figures))")).font(.subheadline.weight(.semibold)).monospacedDigit()
            .foregroundStyle(Color.secondary)
        return Button { withAnimation { scheduledOpen.toggle() } } label: {
            // The figures beside the title while they fit there on one line; else under it (always
            // at accessibility sizes), where they wrap between figures and never inside one (A6-F53).
            ViewThatFits(in: .horizontal) {
                if !typeSize.isAccessibilitySize {
                    HStack(spacing: 6) {
                        title
                        Spacer(minLength: 8)
                        if !figures.isEmpty { soonText.lineLimit(1) }
                    }
                }
                VStack(alignment: .leading, spacing: 2) {
                    title
                    if !figures.isEmpty { soonText.fixedSize(horizontal: false, vertical: true) }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityHint(scheduledOpen ? "Folds the scheduled transactions away" : "Shows the scheduled transactions")
        .listBand(minHeight: 44)
    }

    /// The Scheduled band's figures: "+1,200.00" in and "-480.00" out, their signs saying which.
    /// While amounts are hidden the masks have no sign, so each says it in words: "••• in", "••• out".
    static func bandFigures(incoming: Int64, outgoing: Int64, currency: String) -> [String] {
        let hidden = AmountPrivacy.shared.hidden, mask = AmountPrivacy.mask
        let into = incoming == 0 ? nil : hidden
            ? String(localized: "\(mask) in", comment: "The Scheduled band while amounts are hidden: the money scheduled to come in over the next 30 days, its figure masked (•••).")
            : Money.plus(incoming, currency: currency)
        let out = outgoing == 0 ? nil : hidden
            ? String(localized: "\(mask) out", comment: "The Scheduled band while amounts are hidden: the money scheduled to go out over the next 30 days, its figure masked (•••).")
            : AppLanguage.leftToRight(money(outgoing, currency))
        return [into, out].compactMap { $0 }
    }

    /// The band's figures as one line that may wrap only between them: a sign stays with its
    /// amount (`ReportFigureRowView.signsKept`) and a masked figure with its "in" or "out".
    nonisolated static func bandLine(_ figures: [String]) -> String {
        figures.map { ReportFigureRowView.signsKept($0).replacingOccurrences(of: " ", with: "\u{00A0}") }.joined(separator: "  ")
    }

    private var activeFilters: Int {
        [status, flag, minimum, maximum].count { !$0.isEmpty } + (order != "newest" ? 1 : 0) + (from.isEmpty && through.isEmpty ? 0 : 1)
            + (category.isEmpty || category == target.category ? 0 : 1) + (only.isEmpty ? 0 : 1)
    }

    private var list: some View {
        let currency = store.currency
        // While this filter's rows are on their way and none are in hand, the rows it showed last
        // stay where they are. They're only drawn: what's tapped, selected or exported goes by
        // this filter's own rows (`sections`), so nothing acts on them meanwhile.
        let standing = shown.waiting ? standIn.rows(for: store.pageOwner) : nil
        let drawn = shown.value ?? standing
        let toApprove = drawn?.awaiting ?? 0
        let schedules = drawn?.schedules ?? []
        // Nothing is ever selected the list's way (selecting has its own marks): the binding only
        // lets the list tell which transaction a tap or a hold is on.
        return AppList(selection: .constant([])) {
            if store.viewOnly {
                ViewOnlyChip()
                    .listRowSeparator(.hidden)
                    .listRowBackground(Color.groupedBackground)
            }
            if let account, !selecting {
                Section {
                    AccountSummary(account: account, reconcile: { reconciling = account }, edit: { editAccount(account) },
                                   pay: { paying = account.text("id") }, loan: { loanFor = account.text("id") },
                                   record: { recordingLoan = account.text("id") }, importFile: { importing = true })
                }
                .listRowSeparator(.hidden)
                .listRowInsets(EdgeInsets(top: 8, leading: 16, bottom: 10, trailing: 16))
                .listRowBackground(Color.groupedBackground)
            }
            // What a savings account earns, or the certificates a term deposit account holds (TermDeposits.swift).
            if store.supportsDeposits, let account, !selecting, account.keepsDeposits {
                Section { DepositCard(account: account, desk: depositDesk) { depositsOpen = true } }
                .listRowSeparator(.hidden)
                .listRowInsets(EdgeInsets(top: 0, leading: 16, bottom: 10, trailing: 16))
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
            if let account, !selecting, !brokerPromptHidden, Investments.promptable(account, budget: store.budget, accounts: AccountsKeep.shared.latest(store)) {
                Section {
                    BrokerPrompt(setUp: { holdingsSetup.choosing = account }, dismiss: {
                        brokerPromptHidden = true
                        UserDefaults.standard.set(true, forKey: Investments.promptHiddenKey)
                    })
                }
                .listRowSeparator(.hidden)
                .listRowInsets(EdgeInsets(top: 0, leading: 16, bottom: 10, trailing: 16))
                .listRowBackground(Color.groupedBackground)
            }
            if let filterLine {
                Section {
                    HStack {
                        Image(systemName: "line.3.horizontal.decrease.circle.fill").foregroundStyle(Color.urAccent)
                        Text(amounts: filterLine).font(.subheadline).lineLimit(2)
                        Spacer()
                        // Search's view and chips are what the register was opened on: Clear has
                        // nothing to clear when they're all the line names.
                        if !from.isEmpty || !through.isEmpty || activeFilters > 0 {
                            Button("Clear") { clearFilters() }.font(.subheadline.weight(.semibold)).buttonStyle(.borderless)
                        }
                    }
                }
                .plainRow()
                .listRowSeparator(.hidden)
                .listRowBackground(Color.groupedBackground)
            }
            if let missingLine, !selecting {
                Section {
                    Label(missingLine, systemImage: "exclamationmark.circle").font(.subheadline).foregroundStyle(Color.secondary)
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
                .heldStill(shown.held || standing != nil)
            }
            if suggested.suggested > 0 && !selecting {
                Section {
                    Notice(text: String(localized: "\(suggested.suggested) of these have a suggested category", locale: .app), tone: "info", icon: "tag.fill",
                           action: String(localized: "Review")) { filing = true }
                }
                .listRowSeparator(.hidden)
                .listRowInsets(EdgeInsets(top: 6, leading: 16, bottom: 10, trailing: 16))
                .listRowBackground(Color.groupedBackground)
            }
            if !schedules.isEmpty && !selecting {
                Section {
                    if scheduledOpen {
                        ForEach(showAllScheduled ? schedules : Array(schedules.prefix(3)), id: \.idText) { schedule in
                            ScheduleLine(schedule: schedule, account: target.account, currency: currency) { editingSchedule = IdentifiedJSON(value: schedule) }
                                .selectionDisabled()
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
                .heldStill(shown.held || standing != nil)
            }
            if let sections = drawn?.sections {
                if sections.isEmpty || sections.allSatisfy(\.lines.isEmpty) {
                    Section {
                        if case .failed(let message) = matchState {
                            // The engine couldn't say what matches: why, rather than rows it didn't choose.
                            EmptyState(title: String(localized: "Couldn’t complete that"), detail: message, symbol: "exclamationmark.triangle",
                                       action: String(localized: "Retry")) { askMatcher() }
                        } else if matchState == .loading {
                            // The matcher's first answer is on its way (Request 57).
                            if matchSlow { ProgressRow("Finding matching transactions…") }
                        } else if status == "approval" && query.isEmpty && toApprove == 0 {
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
                // Rows stay in use while an edit's rows are worked out: what a row does reads
                // its transaction by id when it runs, not the row's moment-old copy.
                RegisterRows(sections: sections, window: window, account: target.account, selecting: selecting, selected: selected,
                             openId: pane?.openId ?? (target.focus.isEmpty ? nil : target.focus), guide: stop("row"),
                             categorizing: $categorizing, removingEstimate: $removingEstimate)
            }
            Color.clear.frame(height: AddTransactionButton.listClearance).listRowSeparator(.hidden).listRowBackground(Color.clear)
                // The list's end in view while rows are still unlisted (another filter chosen far
                // down the last one's rows, past the rows that ask): the next rows are added.
                .onAppear { window.asked(.now(window.limit)) }
        }
        .listStyle(.plain)
        .contextMenu(forSelectionType: String.self, menu: rowMenu, primaryAction: open)
        .pageGround()
        // The line along the top over rows that are on screen, its own or the ones held for
        // them; the spinner in the middle only over none.
        .pageProgress(updating: shown.slow && drawn != nil, starting: shown.slow && shown.waiting && drawn == nil)
        .shrinksAddButton(addShrink)
        .whenScrollingRests { window.rested() }
        .refreshable {
            store.foreground(force: true)
            await sync.syncAutomatically()
        }
        .navigationDestination(isPresented: $connectingBroker) { InvestmentsView() }
        .navigationDestination(isPresented: $holdingsOpen) {
            if let account { HoldingsPageView(account: account) }
        }
        .navigationDestination(isPresented: $depositsOpen) {
            if store.supportsDeposits, let account { DepositPageView(account: account) }
        }
        // Every account's, so an account's own list doesn't offer it.
        .filingCounts($suggested, wanted: category == NeedsCategory && target.account.isEmpty && !store.viewOnly)
        .needsCategorySheet($filing)
        .sheet(item: $depositDesk.form) { DepositFormSheet(request: $0) }
        .sheet(item: $deposits) { request in DepositsReview(request: request) {} }
        .holdingsSetup($holdingsSetup) { connectingBroker = true }
    }

    private var filterSummary: String {
        var parts: [String] = []
        // The ones a card of the assistant named: "Assistant · 3 transactions".
        if !only.isEmpty { parts += [String(localized: "Assistant"), transactionCount(only.count)] }
        // Search's view: its ids are the whole membership (Request 57).
        if let scope = target.scope {
            parts += [String(localized: "search.register.view", defaultValue: "Search",
                             comment: "A noun, not the Search button: names search's list of transactions in the register's title, \"Search · 12 transactions\"."),
                      transactionCount(scope.count)]
        }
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
        else if !category.isEmpty && category != target.category { parts.append(withSubcategory(categoryName(category))) }
        if order != "newest" { parts.append(orderLabel) }
        if !minimum.isEmpty || !maximum.isEmpty { parts.append(amountRange) }
        parts += target.chips.map { SearchWords.chip($0, budget: store.budget) }.filter { !$0.isEmpty }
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

    /// The amounts as typed (or a saved view's), the mask for each while amounts are hidden.
    private var amountRange: String {
        let hidden = AmountPrivacy.shared.hidden
        let low = hidden ? AmountPrivacy.mask : minimum, high = hidden ? AmountPrivacy.mask : maximum
        if minimum.isEmpty { return String(localized: "Up to \(high)") }
        if maximum.isEmpty { return String(localized: "At least \(low)") }
        return String(localized: "\(low) to \(high)")
    }

    private func categoryName(_ id: String) -> String {
        id == Unassigned ? String(localized: "Unassigned") : store.budget?.row("categories", id: id)?.text("name") ?? String(localized: "Category")
    }

    private func clearFilters() {
        status = ""; flag = ""; order = "newest"; from = ""; through = ""; datePreset = "all"; category = target.category; minimum = ""; maximum = ""; only = []
    }

    /// Opens the account's form on the type the engine reads it as, as the accounts list does.
    private func editAccount(_ account: JSON) {
        let editingType = AccountsKeep.shared.latest(store)?.account(account.text("id"))?.editingType
        accountForm = AccountFormRequest(account: account, editingType: editingType)
    }

    /// Opens a transaction's form: beside the list where there's room, else over the screen.
    private func edit(_ request: TransactionEditorRequest) {
        guard store.requireEditAccess() else { return }
        if let pane { pane.open(request) } else { editing = request }
    }

    /// The row listed for a transaction, by its id.
    private func line(_ id: String) -> TransactionLine? {
        sections?.lazy.flatMap(\.lines).first { $0.id == id }?.formatted
    }

    /// A tap on a transaction: it opens, or while selecting, it's picked or let go.
    private func open(_ ids: Set<String>) {
        guard ids.count == 1, let id = ids.first, line(id) != nil else { return }
        if selecting {
            if selected.contains(id) { selected.remove(id) } else { selected.insert(id) }
        } else if let transaction = store.budget?.row("transactions", id: id) {
            edit(TransactionEditorRequest(transaction: transaction, account: target.account))
        }
    }

    /// What can be done to a transaction held down, made only once it's held.
    @ViewBuilder private func rowMenu(_ ids: Set<String>) -> some View {
        if !selecting, ids.count == 1, let id = ids.first, let line = line(id) {
            Button { open([id]) } label: { Label("Edit", systemImage: "pencil") }
            if line.cleared != "reconciled" {
                Button { toggleCleared(line) } label: { Label(line.cleared == "cleared" ? "Mark uncleared" : "Mark cleared", systemImage: "checkmark.circle") }
            }
            Menu {
                Button("No flag") { bulk([line.id], "flag") }
                ForEach(flagChoices(store.budget ?? [:]), id: \.id) { choice in
                    Button(choice.name) { bulk([line.id], "flag", choice.id) }
                }
            } label: { Label("Flag", systemImage: "flag") }
            if line.categorizable {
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
            // A planned loan payment's lines change shape only on its review sheet (brief 06, L07).
            if let t = store.budget?.row("transactions", id: line.id), let loan = LoanQuote.plannedLoanPaid(store.budget, t) {
                Button { reshaping = LoanReshapeRequest(transactionId: line.id, loanAccountId: loan) } label: {
                    Label("Review payment lines…", systemImage: "building.columns")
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
            Button(role: .destructive) {
                if let request = LoanEstimateRequest.of(line.id, in: store.budget) {
                    removingEstimate = request
                } else {
                    bulk([line.id], "delete", done: String(localized: "Deleted \(line.payee)."))
                }
            } label: { Label("Delete", systemImage: "trash") }
        }
    }

    private func toggleCleared(_ line: TransactionLine) { Self.toggleCleared(line, account: target.account, in: store) }

    /// From the transaction as it is now, not as its row last showed it. A row narrowed to some of
    /// a movement's legs clears those legs alone: "Reserve" in Savings never clears the 20 leg.
    fileprivate static func toggleCleared(_ line: TransactionLine, account: String, in store: BudgetStore) {
        guard store.requireEditAccess() else { return }
        if !line.legs.isEmpty, let t = store.budget?.row("transactions", id: line.id) {
            // Saved as an editor saves it, refused if it changed since; with no day to save
            // through, so a mark on a later day's transaction makes nothing a schedule.
            if let edited = clearing(t, legs: line.legs, account: account) {
                store.enqueue { try await $0.command("saveTransaction", ["transaction": edited], original: (collection: "transactions", record: t)) }
            }
            return
        }
        let now = store.budget?.row("transactions", id: line.id).map { t -> String in
            let statuses = account.isEmpty ? [t.text("status")] : registerStatuses(t, account: account)
            return statuses.first ?? t.text("status")
        } ?? line.cleared
        bulk([line.id], "status", now == "cleared" ? "uncleared" : "cleared", account: account, in: store)
    }

    /// `t` with its legs `legs` into `account` marked cleared, or uncleared when the first of them
    /// is cleared already: every other line as it was, a reconciled leg left alone. Nil when
    /// nothing would change.
    nonisolated static func clearing(_ t: JSON, legs: [Int], account: String) -> JSON? {
        var splits = t.rows("splits")
        let mine = legs.filter { splits.indices.contains($0) && !account.isEmpty && splits[$0].text("transferAccountId") == account }
        guard let first = mine.first else { return nil }
        let next = splits[first].text("transferStatus", "uncleared") == "cleared" ? "uncleared" : "cleared"
        var changed = false
        for i in mine where splits[i].text("transferStatus", "uncleared") != "reconciled" && splits[i].text("transferStatus", "uncleared") != next {
            splits[i]["transferStatus"] = .string(next)
            changed = true
        }
        guard changed else { return nil }
        var edited = t
        edited["splits"] = .array(splits)
        return edited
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

    /// As the register's rows change under a selection (a search typed, a transaction deleted on
    /// another device), the selected ones no longer listed are let go (`selection(_:among:)`).
    private func keepSelectionToWhatsListed() {
        guard selecting, !selected.isEmpty, let sections else { return }
        let kept = Self.selection(selected, among: sections.lazy.flatMap(\.lines).map(\.id))
        if kept.count != selected.count { selected = kept }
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
                if sections?.lazy.flatMap(\.lines).contains(where: { !$0.approved && selected.contains($0.id) }) == true {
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

    /// Filters and what can be done to the register, in one menu (Request 70: as before Search
    /// UrBudget, whose words this register's search can still go on to).
    private var filterMenu: some View {
        Menu {
            if searchInMenu {
                Button { searching = true } label: { Label("Search these transactions", systemImage: "magnifyingglass") }
            }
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
            // The one chosen is marked by its rule, never by dates that happen to match a preset.
            Menu("Dates") {
                Button { from = ""; through = ""; datePreset = "all" } label: { checked(String(localized: "Any date"), datePreset == "all" && from.isEmpty && through.isEmpty) }
                ForEach(datePresets, id: \.id) { preset in
                    Button { (from, through) = SavedViews.range(preset.id); datePreset = preset.id } label: { checked(preset.label, datePreset == preset.id) }
                }
            }
            SavedViewsMenu(model: savedViews, budget: store.budget ?? [:], state: viewState,
                           // Search's temporary list of ids is never saved as a view (Request 57).
                           savable: target.scope == nil && target.chips.isEmpty && (minimum.isEmpty || (try? Money.parse(minimum)) != nil) && (maximum.isEmpty || (try? Money.parse(maximum)) != nil),
                           apply: applyView)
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
            // A stale view's figures aren't for leaving the app (Request 57).
            .disabled(sections?.allSatisfy(\.lines.isEmpty) ?? true || shown.waiting || matchState == .stale)
            if !search.isEmpty {
                Divider()
                // The words go to Search UrBudget, and nothing else of this register (Request 57).
                Button { searchHost?.open(page: "transactions", accountId: target.account.isEmpty ? nil : target.account, text: search) } label: {
                    Label("Search all of UrBudget", systemImage: "magnifyingglass")
                }
            }
        } label: {
            // Its name with the symbol: the bar shows the symbol alone, and the menu a narrow bar
            // folds it into (an iPad's "•••") shows both, as More actions does.
            Label("Filters and actions", systemImage: activeFilters > 0 ? "line.3.horizontal.decrease.circle.fill" : "line.3.horizontal.decrease.circle")
        }
        .accessibilityLabel("Filters and actions")
        .accessibilityValue(activeFilters > 0 ? Text("\(activeFilters) filters on") : Text(""))
    }

    /// A menu choice, ticked when it's the one in force.
    @ViewBuilder private func checked(_ title: String, _ on: Bool) -> some View {
        if on { Label(title, systemImage: "checkmark") } else { Text(title) }
    }

    /// Whether the list shows less than the whole register, so an export takes just what it shows.
    private var filtered: Bool { !target.account.isEmpty || !category.isEmpty || !query.isEmpty || activeFilters > 0 || target.scope != nil || !target.chips.isEmpty }

    private func export() {
        var params: JSON = [:]
        if filtered { params["ids"] = JSON(Array(Set(sections?.flatMap { $0.lines.map(\.id) } ?? []))) }
        if !target.account.isEmpty { params["accountId"] = .string(target.account) }
        Task {
            do {
                let csv = try await store.query("exportRegister", params)
                exportFile = TextFile(data: Data(csv.string.utf8))
                RealValuesRequest.ask(.export, into: $realValues) { exporting = true }
            } catch {
                store.error = error.localizedDescription
            }
        }
    }
}

/// A JSON record that sheets can present by its id.
struct IdentifiedJSON: Identifiable {
    var value: JSON
    var id: String { value.text("id") }
}

/// How many of a register's rows its list holds. A list reads through every row it's given
/// whenever any of them changes, so a long register is given its first screenfuls, then a few
/// hundred, then more as the end of those comes near: an edit costs a register of three thousand
/// what it costs one of three hundred. Searching, selecting all and a selection's total read the
/// register's rows themselves (`sections`), never the list's.
///
/// Adding rows is itself a pass over the whole list, a few frames long, so it waits for the list
/// to come to rest where it can: a row well short of the end says more is wanted (`early`), and
/// they're added when the scrolling next stops. A flick that never stops reaches the row nearer
/// the end (`lead`), which adds them there and then.
@MainActor @Observable private final class RegisterWindow {
    /// Enough to fill a tall window twice over, as the register first shows.
    static let first = 40
    /// What's listed once those are drawn, and what's added each time the end comes near.
    static let step = 300
    /// How many rows before the end of what's listed more is wanted, for when the list next rests.
    static let early = 200
    /// How many rows before the end more is added at once: well ahead of a flick.
    static let lead = 80

    /// What a row asks for as it comes into view, with how many rows were listed when it was made.
    enum Ask: Equatable { case soon(Int), now(Int) }

    private(set) var limit = RegisterWindow.first
    /// More rows are wanted the next time the list rests.
    @ObservationIgnored private var wanted = false

    /// The rest of the first step, once the first rows have been drawn.
    func fill() { if limit < Self.step { limit = Self.step } }
    /// A row's word as it comes into view. One made for an earlier count of rows has been answered.
    func asked(_ ask: Ask) {
        switch ask {
        case .soon(let listed): if limit == listed { wanted = true }
        case .now(let listed): if limit == listed { add() }
        }
    }
    /// The list came to rest.
    func rested() { if wanted { add() } }
    private func add() {
        wanted = false
        limit = limit < Self.step ? Self.step : limit + Self.step
    }
    /// Lists at least `rows` rows (search's focus further down).
    func reach(_ rows: Int) {
        guard limit < rows else { return }
        limit = (rows / Self.step + 1) * Self.step
    }
    /// Another filter's rows start from the top of theirs.
    func startOver() {
        wanted = false
        if limit > Self.step { limit = Self.step }
    }
}

private extension View {
    /// Runs `action` each time the scrolling under it stops. iOS 17 has no word of that.
    @ViewBuilder func whenScrollingRests(_ action: @escaping @MainActor () -> Void) -> some View {
        if #available(iOS 18.0, *) {
            onScrollPhaseChange { _, phase in if phase == .idle { action() } }
        } else {
            self
        }
    }
}

/// The register's days and their rows, a view of its own in the page's list. The page is worked
/// through again by much that leaves the rows as they were (a sheet opening, a message, another
/// of the budget's figures), and only what's said here is compared to tell: its rows, never a
/// closure of the page's. What a row does, it does by its transaction's id (`TransactionRow`).
private struct RegisterRows: View, Equatable {
    var sections: [DaySection]
    var window: RegisterWindow
    /// The register's account, or none for all of them.
    var account: String
    var selecting: Bool
    var selected: Set<String>
    /// The transaction open beside the list (a wide window), marked as the selected ones are.
    var openId: String?
    /// The tour's stop on the first row, on the tab's own register.
    var guide: GuideStop?
    @Binding var categorizing: String?
    @Binding var removingEstimate: LoanEstimateRequest?

    nonisolated static func == (a: RegisterRows, b: RegisterRows) -> Bool {
        a.sections == b.sections && a.window === b.window && a.account == b.account && a.selecting == b.selecting
            && a.selected == b.selected && a.openId == b.openId && a.guide == b.guide
    }

    var body: some View {
        let limit = window.limit
        let listed = Self.listed(sections, limit: limit)
        let first = sections.first { !$0.lines.isEmpty }?.lines.first?.id
        ForEach(listed.sections) { section in
            Section {
                ForEach(section.lines) { line in
                    TransactionRow(line: line.formatted, account: account, selecting: selecting, isSelected: selected.contains(line.id),
                                   isOpen: !selecting && openId == line.id, guide: line.id == first ? guide : nil,
                                   asks: line.id == listed.now ? .now(limit) : line.id == listed.soon ? .soon(limit) : nil,
                                   window: window, categorizing: $categorizing, removingEstimate: $removingEstimate)
                }
            } header: {
                let label = section.label
                if !label.isEmpty { Text(label).font(.body.weight(.bold)).foregroundStyle(Color.primary).listBand(minHeight: 44) }
            }
        }
    }

    /// The sections holding the first `limit` rows and, while there are more, the two rows that
    /// ask for them as they come into view (`RegisterWindow.early` and `.lead` from the end).
    static func listed(_ sections: [DaySection], limit: Int) -> (sections: [DaySection], soon: String?, now: String?) {
        var left = limit
        var shown: [DaySection] = []
        var more = false
        for section in sections {
            if left == 0 {
                guard section.lines.isEmpty else { more = true; break }
            } else if section.lines.count > left {
                var part = section
                part.lines = Array(section.lines.prefix(left))
                shown.append(part)
                more = true
                break
            } else {
                shown.append(section)
                left -= section.lines.count
            }
        }
        guard more else { return (shown, nil, nil) }
        return (shown, row(RegisterWindow.early, fromTheEndOf: shown), row(RegisterWindow.lead, fromTheEndOf: shown))
    }

    /// The row that many from the last, or the first where there aren't that many.
    private static func row(_ back: Int, fromTheEndOf shown: [DaySection]) -> String? {
        var back = back
        for section in shown.reversed() {
            if section.lines.count > back { return section.lines[section.lines.count - 1 - back].id }
            back -= section.lines.count
        }
        return shown.first { !$0.lines.isEmpty }?.lines.first?.id
    }
}

/// A transaction's row, with what a swipe does to it. A tap and a hold are the list's (`open`,
/// `rowMenu`): a gesture and a menu on every row were laid out with each row as it scrolled in,
/// and a long register stuttered under a flick. It's told apart by what it shows alone, so a row
/// an edit left as it was isn't drawn again; what it does, it does by its transaction's id.
private struct TransactionRow: View, Equatable {
    @Environment(BudgetStore.self) private var store
    var line: TransactionLine
    /// The register's account, or none for all of them: where a swipe and the cleared mark act.
    var account: String
    var selecting: Bool
    var isSelected: Bool
    /// Open beside the list (a wide window).
    var isOpen: Bool
    /// The tour's stop, on the register's first row.
    var guide: GuideStop?
    /// On the two rows that ask for more as they come into view (`RegisterWindow`).
    var asks: RegisterWindow.Ask?
    var window: RegisterWindow
    @Binding var categorizing: String?
    @Binding var removingEstimate: LoanEstimateRequest?

    /// The cleared mark's column at the row's end; the lines under the amount stop short of it.
    private static let clearedColumn: CGFloat = 34

    nonisolated static func == (a: TransactionRow, b: TransactionRow) -> Bool {
        a.line == b.line && a.account == b.account && a.selecting == b.selecting && a.isSelected == b.isSelected
            && a.isOpen == b.isOpen && a.guide == b.guide && a.asks == b.asks && a.window === b.window
    }

    private func toggleCleared() { TransactionsList.toggleCleared(line, account: account, in: store) }
    private func approve() { TransactionsList.bulk([line.id], "approve", account: account, in: store) }

    /// The chips line's end: Approve, then the cleared mark's column.
    @ViewBuilder private var trailing: some View {
        // Approving is a labelled button under the amount, so it never reads as a second cleared mark.
        if !line.approved && !selecting {
            Button(action: approve) {
                Label("Approve", systemImage: "checkmark").font(.footnote.weight(.semibold))
                    .foregroundStyle(Color.urAccent)
                    .padding(.horizontal, 9).frame(minHeight: 26)
                    .background(Color.urAccent.opacity(0.12), in: Capsule())
            }
            .buttonStyle(.plain)
            .fixedSize()
        }
        Color.clear.frame(width: Self.clearedColumn - 6, height: 1)
    }

    /// The chips on one line. Each keeps its whole width (`fixedSize`): a line shares out what's
    /// left evenly among what can shrink, so without it a long chip was cut to its share while
    /// the row had room (`ViewThatFits` picks this only when the whole chips fit).
    private var chipsInline: some View {
        HStack(spacing: 6) {
            ForEach(line.chips, id: \.self) { chip in
                TagChip(text: chip.text, attention: chip.attention, positive: chip.positive).fixedSize()
            }
            Text(line.accountName).font(.subheadline).foregroundStyle(Color.secondary).lineLimit(1)
                .frame(minWidth: 0, idealWidth: 0, maxWidth: .infinity, alignment: .trailing)
                .padding(.leading, 4)
            trailing
        }
    }

    /// One chip a line, then the account's name and the line's end under them.
    private var chipsStacked: some View {
        VStack(alignment: .leading, spacing: 4) {
            ForEach(line.chips, id: \.self) { chip in
                TagChip(text: chip.text, attention: chip.attention, positive: chip.positive)
            }
            if !line.accountName.isEmpty || (!line.approved && !selecting) {
                HStack(spacing: 6) {
                    Spacer(minLength: 4)
                    if !line.accountName.isEmpty {
                        Text(line.accountName).font(.subheadline).foregroundStyle(Color.secondary).lineLimit(1)
                    }
                    trailing
                }
            }
        }
    }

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
                    Text(amounts: line.amountText).figure(17, weight: .semibold).lineLimit(1).layoutPriority(1)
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
                // A split's lines one a line, each path whole, in every language, size and with
                // amounts hidden (its masked figures are short enough to squeeze onto one line,
                // where the paths were cut). Other chips in full on one line, the account's name
                // giving way first; when they don't fit (large text), one chip a line.
                if line.parts.isEmpty {
                    ViewThatFits(in: .horizontal) {
                        chipsInline
                        chipsStacked
                    }
                } else {
                    chipsStacked
                }
                if !line.memo.isEmpty {
                    Text(line.memo).font(.subheadline).foregroundStyle(Color.secondary).lineLimit(1).padding(.trailing, Self.clearedColumn)
                }
            }
            // The line under every row starts where the row does, a transfer's or a flagged one's
            // too (it would start at the payee, past the mark before it).
            .alignmentGuide(.listRowSeparatorLeading) { $0[.leading] }
        }
        .padding(.vertical, 3)
        .opacity(line.future ? 0.6 : 1)
        .accessibilityElement(children: .combine)
        .guideTarget(guide)
        .listRowInsets(EdgeInsets(top: 7, leading: 16, bottom: 8, trailing: 10))
        // Selected rows are marked, and so is the one open beside the list.
        .listRowBackground(isSelected || isOpen ? Color.urAccent.opacity(0.12) : Color.cardBackground)
        .swipeActions(edge: .leading, allowsFullSwipe: true) {
            if line.cleared != "reconciled" && !selecting {
                Button(action: toggleCleared) {
                    Label(line.cleared == "cleared" ? "Uncleared" : "Cleared", systemImage: line.cleared == "cleared" ? "circle.dashed" : "checkmark.circle")
                }
                .tint(.urPositive)
            }
            if !line.approved && !selecting {
                Button(action: approve) { Label("Approve", systemImage: "hand.thumbsup") }
                    .tint(.urAccent)
            }
            if line.categorizable && line.chips.contains(where: \.attention) && !selecting {
                Button { categorizing = line.id } label: { Label("Categorize", systemImage: "tag") }.tint(.urWarning)
            }
        }
        .swipeActions(edge: .trailing) {
            if !selecting {
                Button(role: .destructive) {
                    if let request = LoanEstimateRequest.of(line.id, in: store.budget) {
                        removingEstimate = request
                    } else {
                        TransactionsList.bulk([line.id], "delete", account: account, in: store, done: String(localized: "Deleted \(line.payee)."))
                    }
                } label: { Label("Delete", systemImage: "trash") }
            }
        }
        .onAppear { if let asks { window.asked(asks) } }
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
    @Environment(\.dynamicTypeSize) private var typeSize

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
                Text(title(t, amount: amount))
                    .font(.body.weight(.semibold)).foregroundStyle(Color.secondary).lineLimit(1)
                Spacer()
                Text(amounts: Money.plus(amount, currency: currency)).figure(17, weight: .semibold)
                    .foregroundStyle(amount > 0 ? Color.urPositive : .secondary)
            }
            let whenText = Text(paused ? String(localized: "Paused") : when(next, today: today, due: due))
                .font(.subheadline).foregroundStyle(due ? Color.urWarning : .secondary)
            // At accessibility sizes the date and the buttons go under the category, each whole,
            // as the budget rows stack, rather than breaking inside a date or a word.
            if typeSize.isAccessibilitySize {
                VStack(alignment: .leading, spacing: 6) {
                    if let categoryName { TagChip(text: categoryName) }
                    whenText
                    if !paused { HStack(spacing: 8) { actions(next: next, today: today) } }
                }
            } else {
                HStack(spacing: 8) {
                    if let categoryName { TagChip(text: categoryName) }
                    whenText
                    Spacer()
                    if !paused { actions(next: next, today: today) }
                }
            }
        }
        .opacity(paused ? 0.55 : 1)
        .contentShape(Rectangle())
        .onTapGesture(perform: edit)
        .contextMenu {
            Button(action: edit) { Label("Edit", systemImage: "pencil") }
            Button { store.workflow(ScheduleActions.paused(id: schedule.text("id"), !paused)) } label: {
                Label(paused ? "Resume" : "Pause", systemImage: paused ? "play" : "pause")
            }
            Button(role: .destructive) { confirmDelete = true } label: { Label("Delete", systemImage: "trash") }
        }
        .confirmationDialog("Delete the \(name) schedule?", isPresented: $confirmDelete, titleVisibility: .visible) {
            Button("Delete schedule", role: .destructive) {
                store.workflow(ScheduleActions.delete(id: schedule.text("id"))) { store.showToast(String(localized: "Deleted the \(name) schedule."), undo: true) }
            }
        } message: {
            Text("Transactions it already entered stay.")
        }
    }

    /// Enter and Skip.
    @ViewBuilder private func actions(next: String, today: String) -> some View {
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

    /// The payee, else a transfer named after the account at its other end from this register's
    /// side, as an entered transfer's row is ("From: Everyday Checking" in the loan's register,
    /// "To: Auto Loan" elsewhere), else "Scheduled".
    private func title(_ t: JSON, amount: Int64) -> String {
        if !t.text("payee").isEmpty { return t.text("payee") }
        let transfer = t.text("transferAccountId")
        let other = !account.isEmpty && transfer == account ? t.text("accountId") : transfer
        guard !transfer.isEmpty, let name = store.budget?.row("accounts", id: other)?.text("name") else { return String(localized: "Scheduled") }
        return transferLabel(amount: amount, name)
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
    @Environment(\.dynamicTypeSize) private var typeSize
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
        // What the account is for, the engine's: its type (an imported one counts), whether it
        // takes a card payment and whether it has loan details.
        let read = AccountsKeep.shared.latest(store)?.account(account.text("id"))
        let name = account.text("name"), type = AccountTypes.label(read?.type ?? account.text("accountType"))
        // The bar says the name; one it has to cut short is whole here.
        let cut = BarTitle.cuts(name)
        VStack(alignment: .leading, spacing: 12) {
            if cut || type != name {
                VStack(alignment: .leading, spacing: 1) {
                    if cut { Text(name).font(.headline).lineLimit(2) }
                    if type != name { Text(type.isEmpty ? " " : type).font(.subheadline).foregroundStyle(Color.secondary) }
                }
            }
            VStack(alignment: .leading, spacing: 2) {
                Text("Working balance").font(.footnote).foregroundStyle(Color.secondary)
                Text(amounts: money(balance, currency)).font(.system(.title, weight: .heavy)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.6)
                    .foregroundStyle(balance < 0 ? Color.urNegative : .primary)
                // A card with a limit: what can still be spent on it (the engine's `creditLeft`).
                if let left = total.flatMap({ $0["creditLeft"].isNull ? nil : $0.long("creditLeft") }) {
                    Text(amounts: String(localized: "Credit left: \(money(left, currency))")).font(.footnote).monospacedDigit()
                        .foregroundStyle(left < 0 ? Color.urNegative : Color.secondary)
                }
            }
            HStack(spacing: 24) {
                Figure(label: String(localized: "Cleared"), value: money(total?.long("cleared") ?? 0, currency))
                Figure(label: String(localized: "Uncleared"), value: money(total?.long("uncleared") ?? 0, currency))
            }
            if read?.cardDestination == true {
                Button(action: pay) { Label("Make a payment", systemImage: "creditcard").frame(maxWidth: .infinity) }
                    .buttonStyle(.borderedProminent)
            }
            if read?.loanCapable == true {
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
        .task(id: store.version) { await AccountsKeep.shared.load(store) }
    }

    /// One of the card's actions: an outlined capsule, its symbol beside its name, as on Android.
    /// At the accessibility text sizes the name needs the symbol's room.
    private func action(_ title: LocalizedStringKey, _ symbol: String) -> some View {
        HStack(spacing: 5) {
            if !typeSize.isAccessibilitySize { Image(systemName: symbol).font(.footnote.weight(.semibold)) }
            Text(title).font(.subheadline.weight(.semibold)).lineLimit(1).minimumScaleFactor(0.8)
        }
        .padding(.horizontal, 8)
        .foregroundStyle(Color.primary)
        .frame(maxWidth: .infinity, minHeight: 40)
        .overlay { Capsule().strokeBorder(Color.urHairline, lineWidth: 1) }
        .contentShape(Capsule())
    }
}

/// Where a loan stands, in its register's card (Android's LoanHeader): what's owed, the rate and
/// payment, when it's paid off and the interest still to pay, with Record payment and its details
/// and planner. A loan account without details asks for them instead. Every figure is the
/// engine's quote for today (loanSummary, brief 06), the same the loan editor and Budget show.
private struct RegisterLoanCard: View {
    @Environment(BudgetStore.self) private var store
    var account: JSON
    var balance: Int64
    var details: () -> Void
    var record: () -> Void
    /// The loan's quote, kept per loan: the card opens on it, and after a change rolls to the new
    /// one rather than blanking to "—" each time.
    @State private var projection = Loaded<JSON?>()

    private var accountId: String { account.text("id") }
    private var terms: JSON? { store.budget?.rows("loans").first { $0.text("accountId") == accountId } }
    private var owed: Int64 { max(0, -balance) }
    private var archived: Bool { account.flag("archived") }
    /// Its type, the engine's (`AccountsKeep`).
    private var type: String { AccountsKeep.shared.latest(store)?.account(accountId)?.type ?? "" }
    /// A type that can have loan details: a debt tracked outside the budget.
    private var loanType: Bool { AccountsKeep.shared.types[type]?.loan == true }
    /// What the quote is read for: the budget's version (the day is DayVersion's).
    private var key: Int { store.version }

    var body: some View {
        if let terms {
            facts(terms)
        } else if account.text("kind") == "tracking" && loanType && !archived {
            prompt
        }
    }

    private func facts(_ terms: JSON) -> some View {
        let currency = store.currency
        let quote = projection.value ?? nil
        let plan = terms["payoffPlan"].isObject ? terms["payoffPlan"] : nil
        // The rate in effect today, the quote's (loans.rs `rate_at`).
        let rate = quote.flatMap { $0.has("rate") ? "\(LoanMath.rateText($0.long("rate"), decimal: Money.decimalMark()))%" : nil } ?? "—"
        let paidOff = quote?.text("unavailable") == "paidOff"
        let owedNow = quote.map { $0.long("owed") } ?? -balance
        return VStack(alignment: .leading, spacing: 12) {
            Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 12) {
                GridRow {
                    Figure(label: String(localized: "Owed"), value: money(max(0, owedNow), currency))
                    Figure(label: String(localized: "Rate"), value: rate)
                    Figure(label: String(localized: "Payment"), value: money(LoanQuote.payment(quote, terms: terms, plan: plan), currency))
                }
                GridRow {
                    Figure(label: String(localized: "Paid off"), value: quote == nil ? "—" : LoanQuote.payoff(quote))
                    Figure(label: String(localized: "Interest to pay"), value: LoanQuote.interest(quote, currency)).gridCellColumns(2)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentTransition(.numericText())
            .accessibilityElement(children: .combine)
            // A6-F8: "Owed" is more than the register while an estimate isn't saved; say by what.
            if let includes = LoanQuote.owedIncludes(quote, currency) {
                Text(amounts: includes).font(.footnote).foregroundStyle(Color.secondary)
            }
            if let quote, quote.text("basis") == "plan", quote["firstOpen"].isObject {
                let open = quote["firstOpen"]
                VStack(alignment: .leading, spacing: 2) {
                    Text(amounts: LoanQuote.installment(open, currency)).foregroundStyle(open.flag("overdue") ? Color.urWarning : Color.primary)
                    if let funding = LoanQuote.funding(quote, currency) { Text(amounts: funding).foregroundStyle(Color.secondary) }
                }
                .font(.footnote)
            }
            if paidOff && owedNow < 0 {
                Text(amounts: String(localized: "\(money(-owedNow, currency)) more was paid than owed: a credit on this loan.")).font(.footnote)
            }
            if let quote, !quote.rows("repairs").isEmpty || !quote.rows("reviews").isEmpty {
                Label("Needs a look: open Loan details & payoff.", systemImage: "exclamationmark.triangle").font(.footnote).foregroundStyle(Color.urWarning)
            }
            if store.supportsPlans && owed > 0 && !archived {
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

    /// The loan's quote for today from the shared engine (loanSummary).
    private func project(_ terms: JSON) async -> JSON? {
        try? await store.query("loanSummary", LoanQuote.ask(accountId))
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
    @State private var edits = FormEdits()

    var body: some View {
        FormSheet(title: request.operation == "payee" ? String(localized: "Change payee") : String(localized: "Change memo"),
                  confirm: String(localized: "Apply"),
                  enabled: request.operation == "memo" || !value.trimmingCharacters(in: .whitespaces).isEmpty, edits: edits) {
            try await apply(value.trimmingCharacters(in: .whitespaces))
        } content: {
            Section {
                TextField(request.operation == "payee" ? "Payee" : "Memo", text: $value)
            } footer: {
                // One selected transaction reads "Applies to the selected transaction. …" (the singular form).
                Text("Applies to all \(count) selected transactions. You can undo it.")
            }
        }
        .notingEdits(edits, .string(value))
        .sheetDetents([.medium])
    }
}

/// The register's dates as its Filters sheet leaves them on Done (`RegisterFiltersSheet`).
enum RegisterFilterDates {
    /// With "Custom range" off: no dates and no preset, whatever the sheet opened on. On: the two
    /// days in order, an unset one as the sheet showed it, and "custom" unless they're still the
    /// days of the preset it opened on (which then keeps moving on with the date). Nil when that's
    /// the rule and days it opened on: the register's are left as they are, so a preset that moved
    /// on while the sheet was up (at midnight) isn't put back.
    static func done(custom: Bool, from: String, through: String, preset: String, opened: (String, String),
                     today: String = Dates.today) -> (preset: String, from: String, through: String)? {
        let chosen: (preset: String, from: String, through: String)
        if custom {
            var from = from.isEmpty ? Dates.addDays(today, -30) : from
            var through = through.isEmpty ? today : through
            if from > through { (from, through) = (through, from) }
            chosen = (preset == "all" || (from, through) != opened ? "custom" : preset, from, through)
        } else {
            chosen = ("all", "", "")
        }
        return chosen == (preset, opened.0, opened.1) ? nil : chosen
    }
}

/// Filters a menu can't hold: an amount range (outflows and inflows alike) and a custom date range.
/// Amounts apply as they're typed; the dates are chosen here and reach the register on Done, so a
/// swipe down leaves its dates as they were.
private struct RegisterFiltersSheet: View {
    @Environment(\.dismiss) private var dismiss
    @Binding var minimum: String
    @Binding var maximum: String
    @Binding var from: String
    @Binding var through: String
    /// The dates' rule: a range set here is "custom"; one opened on a preset stays it unless its days change.
    @Binding var preset: String
    @State private var custom: Bool
    /// The days being chosen, the register's own until Done.
    @State private var start: String
    @State private var end: String
    private let opened: (String, String)

    init(minimum: Binding<String>, maximum: Binding<String>, from: Binding<String>, through: Binding<String>, preset: Binding<String>) {
        _minimum = minimum
        _maximum = maximum
        _from = from
        _through = through
        _preset = preset
        opened = (from.wrappedValue, through.wrappedValue)
        _start = State(initialValue: from.wrappedValue)
        _end = State(initialValue: through.wrappedValue)
        // A range already set opens on its two days: switched on once the sheet was up, the
        // sheet was laid out without them first and then again with them.
        _custom = State(initialValue: !from.wrappedValue.isEmpty || !through.wrappedValue.isEmpty)
    }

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
                        DayPicker(title: String(localized: "From"), iso: Binding(get: { start.isEmpty ? Dates.addDays(Dates.today, -30) : start }, set: { start = $0 }))
                        DayPicker(title: String(localized: "Through"), iso: Binding(get: { end.isEmpty ? Dates.today : end }, set: { end = $0 }))
                    }
                }
                Section {
                    // Clears the register at once, dates too, as the amounts are.
                    Button("Clear these filters", role: .destructive) {
                        minimum = ""; maximum = ""; from = ""; through = ""; start = ""; end = ""; custom = false; preset = "all"
                    }
                }
            }
            .navigationTitle("Filters")
            .inlineTitle()
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { finish() } } }
        }
        .sheetDetents([.medium, .large])
    }

    private func finish() {
        if let chosen = RegisterFilterDates.done(custom: custom, from: start, through: end, preset: preset, opened: opened) {
            (preset, from, through) = chosen
        }
        dismiss()
    }
}

/// An icon over a short title, for a row of equal buttons.
struct StackedLabelStyle: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        VStack(spacing: 3) {
            configuration.icon.font(.system(size: 19)).frame(height: 24)
            configuration.title.font(.caption2.weight(.semibold)).lineLimit(1).minimumScaleFactor(0.75)
        }
        .padding(.horizontal, 2)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .contentShape(Capsule())
    }
}

/// A selection's actions where a phone's tabs were, on the same glass and in the same place, each
/// an equal share of the bar with its symbol over its name, as Android's dock has them.
private struct SelectionDock<Actions: View>: View {
    /// The count and total, where the bar above has no room for them.
    var caption: String?
    @ViewBuilder var actions: Actions

    var body: some View {
        // The tab bar stands 22 points above the screen's foot, inside the home indicator's room.
        let inset = FoldWindow.bottomInset
        VStack(spacing: 0) {
            if let caption {
                Text(caption).font(.footnote.weight(.semibold)).monospacedDigit().lineLimit(1)
                    .padding(.top, 8).padding(.horizontal, 16)
            }
            HStack(spacing: 0) { actions }
                .frame(height: 54)
        }
        .buttonStyle(DockButtonStyle())
        .menuStyle(.button)
        .foregroundStyle(Color.primary)
        .padding(4)
        .glassCapsule()
        .frame(maxWidth: 560)
        .padding(.horizontal, 21)
        .padding(.bottom, inset > 0 ? 22 - inset : 10)
    }
}

/// An action on the selection's dock: lit as a tab is while it's held, faint while there's
/// nothing selected for it to act on.
private struct DockButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View { DockButton(configuration: configuration) }

    private struct DockButton: View {
        let configuration: ButtonStyleConfiguration
        @Environment(\.isEnabled) private var enabled

        var body: some View {
            configuration.label
                .opacity(enabled ? 1 : 0.35)
                .background { Capsule().fill(Color.primary.opacity(configuration.isPressed ? 0.1 : 0)) }
                .animation(.snappy(duration: 0.16), value: configuration.isPressed)
        }
    }
}

/// The Transactions tab. On a wide window a transaction opens beside the register, which stays in
/// use: another row takes its place (asking first if what's typed would be lost), and Cancel or
/// Save leaves the list on its own again.
struct RegisterTab: View {
    @Environment(BudgetStore.self) private var store
    var target: RegisterTarget
    @Environment(\.fold) private var fold
    @State private var span = WindowSpan()
    @State private var pane = EditorPane()

    var body: some View {
        // By the window's width, or by a fold: the register ends where it runs and the form takes the far side.
        let split = WideLayout.split(.register, span: span, fold: fold)
        ListDetail(split: split) {
            NavigationStack { TransactionsList(target: target, searchTab: .transactions) }
                .environment(\.editorPane, split == nil ? nil : pane)
        } detail: {
            FarSide(pane: pane) {
                PaneHint(title: "No transaction open", detail: store.viewOnly ? "You can view this budget, but not change it. Its owner can make you an editor." : "Tap one in the list to see or change it here.", symbol: "list.bullet.rectangle")
            }
        }
        .measuringSpan($span)
        .belowTopTabs(split != nil && split?.hinge != true)
        .guarding(pane, shown: split != nil)
    }
}
