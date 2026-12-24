import Foundation

/// Read-only presentation index for the register, prepared off the main thread once per budget snapshot.
struct RegisterIndex: Sendable {
    struct Entry: Sendable {
        var transaction: JSON
        var id: String
        var date: String
        var created: String
        var payeeOrder: String
        var amount: Int64
        var accountAmounts: [String: Int64]
        var status: String
        var accountStatuses: [String: [String]]
        var approved: Bool
        var flag: String
        /// The flag each of its accounts' registers shows for it (`registerFlag`): a transfer seen
        /// from the account it goes to carries that side's own, which is the one Flag writes there.
        var accountFlags: [String: String]
        /// Which lines need a category (the engine's `needsCategory`), by split index.
        var needsCategory: Set<Int>
        /// As spending: how much of it has come back, or nil when it can't be reimbursed.
        var reimbursed: Reimbursements.Status? = nil
        /// Money in that pays something back.
        var reimbursement = false

        func amount(for account: String) -> Int64 { account.isEmpty ? amount : accountAmounts[account] ?? 0 }
        /// The flag as one account's register shows it, or its own where every account is listed.
        func flag(for account: String) -> String { account.isEmpty ? flag : accountFlags[account] ?? flag }
    }

    struct Filter: Hashable, Sendable {
        var account = ""
        var status = ""
        var category = ""
        var flag = ""
        var from = ""
        var through = ""
        var minimum: Int64?
        var maximum: Int64?
        var invalidAmount = false
        var search = ""
        var order = "newest"
        /// Only these transactions, by id; empty for any.
        var only: Set<String> = []
        /// Search's temporary view (Request 57): when set, exactly these transactions and no
        /// others, an empty set an empty view. The other filters only narrow within it.
        var scope: Set<String>?
        /// With `category`, which of its lines (`SubcategoryChoice.key`): all of them, the plain ones,
        /// or one child's, on a single line.
        var subcategory = ""
        /// The shared matcher's answer for the filters above (Request 57, RegisterMatching.swift):
        /// what matches, which only the ids and the account narrow here. Nil with nothing to
        /// match: every row.
        var matched: RegisterMatched?
        /// See all's chips the fields above can't say (`RegisterTarget.chips`): only the matcher reads them.
        var terms: [RegisterTerm] = []
        /// Search's focus (Request 57): the receipt it opened on and the lines it matched there (split
        /// indexes), which its row shows as a match on them shows: "Reserve" in Savings, the 30 leg.
        /// Inspection only: it narrows no list.
        var focus: [String: [Int]] = [:]

        /// `focus` for a receipt and its line keys (`{id}:{ordinal}`); empty without lines.
        static func focusLines(_ id: String, _ keys: [String]) -> [String: [Int]] {
            let ordinals = keys.compactMap { key -> Int? in
                guard let colon = key.lastIndex(of: ":"), key[..<colon] == id else { return nil }
                return Int(key[key.index(after: colon)...])
            }
            return id.isEmpty || ordinals.isEmpty ? [:] : [id: ordinals]
        }
    }

    /// A category and the subcategory chosen with it, as the register keeps the pair.
    static func pair(_ category: String, _ child: String?) -> String { "\(category)\u{0}\(child ?? "")" }

    let entries: [Entry]
    /// Stable positions into entries. A filter can keep this order without copying or sorting receipts.
    private let newest: [Int]

    /// How many transactions wait for approval in an account (or all of them).
    func awaitingApproval(_ account: String = "") -> Int { awaitingApprovalIds(account).count }

    func awaitingApprovalIds(_ account: String = "") -> Set<String> {
        Set(entries.lazy.filter { !$0.approved && (account.isEmpty || $0.accountAmounts[account] != nil) }.map(\.id))
    }

    /// The transactions waiting for approval in an account's register (or all), read from the
    /// budget as it stands rather than from an index of an earlier snapshot.
    static func awaitingApproval(in budget: JSON, account: String = "") -> Set<String> {
        Set(budget.rows("transactions").lazy
            .filter { !$0.flag("approved", true) && (account.isEmpty || accountIds($0).contains(account)) }
            .map { $0.text("id") })
    }

    /// The accounts whose registers show a transaction: its own, and those it transfers to.
    static func accountIds(_ t: JSON) -> Set<String> {
        var ids: Set<String> = [t.text("accountId")]
        if !t.text("transferAccountId").isEmpty { ids.insert(t.text("transferAccountId")) }
        for part in t.rows("splits") where !part.text("transferAccountId").isEmpty { ids.insert(part.text("transferAccountId")) }
        return ids
    }

    /// The matcher's answer (every row with nothing to match), within the ids and the account, in
    /// the register's order.
    func matching(_ filter: Filter) -> [Entry] {
        positions(filter).map { entries[$0] }
    }

    func positions(_ filter: Filter) -> [Int] {
        if filter.invalidAmount || filter.scope?.isEmpty == true { return [] }
        let defaultOrder = !["oldest", "amount", "payee"].contains(filter.order)
        if defaultOrder, filter.matched == nil, filter.only.isEmpty, filter.scope == nil, filter.account.isEmpty {
            return newest
        }
        // Non-default sorts keep the original ledger order on ties.
        var found = (defaultOrder ? newest : Array(entries.indices)).filter { i in
            let row = entries[i]
            return (filter.matched?.receipts.contains(row.id) ?? true)
                && (filter.only.isEmpty || filter.only.contains(row.id))
                && (filter.scope?.contains(row.id) ?? true)
                && (filter.account.isEmpty || row.accountAmounts[filter.account] != nil)
        }
        switch filter.order {
        case "oldest": found.sort { entries[$0].date < entries[$1].date }
        case "amount": found.sort { entries[$0].amount(for: filter.account) < entries[$1].amount(for: filter.account) }
        case "payee": found.sort { entries[$0].payeeOrder < entries[$1].payeeOrder }
        default: break
        }
        return found
    }

    /// The engine's reads an index is built from, of the budget it indexes.
    struct Reads: Sendable {
        /// Its `reimbursements` for every transaction.
        var moneyBack = Reimbursements(read: [:])
        /// The lines that need a category, by transaction id (`Uncategorized.lines`).
        var needs: [String: Set<Int>] = [:]

        /// Asked of the store's copy of the budget it shows; what can't be had is empty (no marks).
        @MainActor static func load(_ store: BudgetStore, budget: JSON) async -> Reads {
            let moneyBack = await Reimbursements.load(store, budget: budget) ?? Reimbursements(read: [:])
            // What a line is doesn't wait for its date: spending dated later needs a category too
            // (the counts wait until it has happened), as the desktop register says.
            let needs = (try? await store.query("needsCategory", ["asOfDate": "9999-12-31"])).map(Uncategorized.lines) ?? [:]
            return Reads(moneyBack: moneyBack, needs: needs)
        }
    }

    init(budget: JSON, reads: Reads) {
        let moneyBack = reads.moneyBack, needs = reads.needs
        let entries = budget.rows("transactions").map { t in
            let id = t.text("id")
            var amounts: [String: Int64] = [:]
            var statuses: [String: [String]] = [:]
            var flags: [String: String] = [:]
            for account in Self.accountIds(t) {
                amounts[account] = registerAmount(t, account: account)
                statuses[account] = registerStatuses(t, account: account)
                flags[account] = registerFlag(t, account: account)
            }
            return Entry(
                transaction: t, id: id, date: t.text("date"), created: t.text("createdAt"),
                payeeOrder: t.text("payee").lowercased(), amount: t.long("amount"), accountAmounts: amounts, status: t.text("status"),
                accountStatuses: statuses, approved: t.flag("approved", true), flag: t.text("flag"), accountFlags: flags,
                needsCategory: needs[id] ?? [], reimbursed: moneyBack.status(id), reimbursement: moneyBack.isReimbursement(id))
        }
        self.entries = entries
        newest = entries.indices.sorted {
            let a = entries[$0], b = entries[$1]
            return a.date != b.date ? a.date > b.date : a.created > b.created
        }
    }
}

/// Money that comes back for something paid, as the engine reads it (`reimbursements`,
/// crates/urbudget-core/src/reimburse.rs): money in whose lines name the expense they pay back
/// (`"reimburses"`), what each expense has had back, and which money in pays something back. A
/// link counts only while the expense it names is in the budget and can still be paid back, which
/// the engine decides: deleting the expense (or making it a transfer) leaves the link inert, and
/// undoing that brings it back.
struct Reimbursements: Sendable {
    /// The line field naming the expense a line pays back.
    static let link = "reimburses"

    /// How much of an expense that can be reimbursed has come back.
    enum Status: Equatable, Hashable, Sendable {
        case none
        /// Part of it, this much.
        case partial(Int64)
        case full
    }

    /// An expense that can be paid back: what it spent that can come back, and how much has.
    struct Expense: Sendable {
        var spent: Int64
        var status: Status
    }

    /// By id: the expenses with money back, and those asked about that can be paid back.
    let expenses: [String: Expense]
    /// Money in that pays something back.
    let deposits: Set<String>

    /// The engine's read (`{expenses: {id: {spent, reimbursed, state}}, deposits: [id]}`).
    init(read: JSON) {
        var expenses: [String: Expense] = [:]
        for (id, e) in read["expenses"].object {
            let back = e.long("reimbursed")
            let status: Status = switch e.text("state") {
            case "full": .full
            case "partial": .partial(back)
            default: .none
            }
            expenses[id] = Expense(spent: e.long("spent"), status: status)
        }
        self.expenses = expenses
        deposits = Set(read["deposits"].array.map(\.string))
    }

    /// The read's parameters for `ids`.
    static func ask(_ ids: [String]) -> JSON { ["ids": JSON(ids)] }

    /// The store's read for every transaction of the budget it shows; nil when it can't be had.
    @MainActor static func load(_ store: BudgetStore, budget: JSON) async -> Reimbursements? {
        let ids = budget.rows("transactions").map { $0.text("id") }
        return (try? await store.query("reimbursements", ask(ids))).map(Reimbursements.init(read:))
    }

    /// How much of it has come back, or nil when it can't be reimbursed (or wasn't asked about).
    func status(_ id: String) -> Status? { expenses[id]?.status }
    func status(_ t: JSON) -> Status? { status(t.text("id")) }

    /// Whether a transaction pays something back, wholly or in part.
    func isReimbursement(_ id: String) -> Bool { deposits.contains(id) }
    func isReimbursement(_ t: JSON) -> Bool { isReimbursement(t.text("id")) }

    /// The expenses a transaction's lines name, each once, in their order (not its own): those
    /// money in, not a transfer, names.
    static func named(_ t: JSON) -> [String] {
        let own = t.text("id")
        var seen: Set<String> = [own]
        return t.rows("splits").compactMap { line -> String? in
            guard line.long("amount") > 0, line.text("transferAccountId").isEmpty else { return nil }
            let id = line.text(link)
            return id.isEmpty || !seen.insert(id).inserted ? nil : id
        }
    }

    /// The categories it was spent from, in the order its lines name them (nil for Unassigned).
    static func categories(_ t: JSON) -> [String?] {
        var seen: [String?] = []
        for line in t.rows("splits") where line.long("amount") < 0 && line.text("transferAccountId").isEmpty {
            let category = line.text("categoryId").isEmpty ? nil : line.text("categoryId")
            if !seen.contains(category) { seen.append(category) }
        }
        return seen
    }

    /// What the transaction editor says of one saved transaction: as spending, how much of it has
    /// come back; as money back, the spending it pays back. One engine read for it and what it names.
    struct Links: Sendable {
        struct Paid: Sendable, Identifiable {
            var id: String
            var expense: JSON
        }

        var spent: Int64 = 0
        /// Nil when it can't be reimbursed.
        var status: Status?
        /// The spending it pays back, each still in the budget and payable.
        var pays: [Paid] = []

        /// `read`: the engine's read asking about it and what it names (`asked`).
        init(budget: JSON, transaction id: String, read: Reimbursements) {
            guard let t = budget.row("transactions", id: id) else { return }
            let named = Reimbursements.named(t)
            if let own = read.expenses[id] {
                spent = own.spent
                status = own.status
            }
            guard read.isReimbursement(id) else { return }
            pays = named.compactMap { expense in
                guard read.expenses[expense] != nil, let row = budget.row("transactions", id: expense) else { return nil }
                return Paid(id: expense, expense: row)
            }
        }

        /// The ids a transaction's read asks about: its own and those its lines name.
        static func asked(_ budget: JSON, transaction id: String) -> [String] {
            [id] + (budget.row("transactions", id: id).map(Reimbursements.named) ?? [])
        }

        /// The editor's links, from the store's read of the budget it shows.
        @MainActor static func load(_ store: BudgetStore, budget: JSON, transaction id: String) async -> Links {
            let read = try? await store.query("reimbursements", Reimbursements.ask(asked(budget, transaction: id)))
            return Links(budget: budget, transaction: id, read: Reimbursements(read: read ?? [:]))
        }
    }
}

/// The category filter for spending that still needs a category.
let NeedsCategory = "__none"
/// The budget's Unassigned (YNAB's Ready to Assign), where a category id would go.
let Unassigned = "__rta"

/// A transaction's amount as one account's register shows it: its own side, or the other side of a transfer.
func registerAmount(_ t: JSON, account: String) -> Int64 {
    if account.isEmpty || t.text("accountId") == account { return t.long("amount") }
    if t.text("transferAccountId") == account { return -t.long("amount") }
    return -t.rows("splits").filter { $0.text("transferAccountId") == account }.reduce(0) { $0 + $1.long("amount") }
}

/// The cleared statuses one account's side of a transaction has.
func registerStatuses(_ t: JSON, account: String) -> [String] {
    if account.isEmpty || t.text("accountId") == account { return [t.text("status")] }
    if t.text("transferAccountId") == account { return [t.text("transferStatus", "uncleared")] }
    return t.rows("splits").filter { $0.text("transferAccountId") == account }.map { $0.text("transferStatus", "uncleared") }
}

func registerMemo(_ t: JSON, account: String) -> String {
    guard !account.isEmpty, account != t.text("accountId") else { return t.text("memo") }
    if t.text("transferAccountId") == account {
        let memo = t["transferSource"].text("memo")
        return memo.isEmpty ? t.text("memo") : memo
    }
    return t.rows("splits").lazy.filter { $0.text("transferAccountId") == account }
        .map { $0["transferSource"].text("memo") }.first { !$0.isEmpty } ?? t.text("memo")
}

/// The flag one account's side of a transaction has, where the engine's Flag writes it for that
/// account (crates/urbudget-core/src/workflows.rs, "flag"): the transaction's own in its own
/// account (and where every account is listed); in the account a transfer goes to, the one kept
/// for that side; and for a split with lines that transfer there, those lines' (it flags them all
/// alike, so the first that has one).
func registerFlag(_ t: JSON, account: String) -> String {
    if account.isEmpty || t.text("accountId") == account { return t.text("flag") }
    if t.text("transferAccountId") == account { return t["transferSource"].text("flag_color") }
    return t.rows("splits").lazy.filter { $0.text("transferAccountId") == account }
        .map { $0["transferSource"].text("flag_color") }.first { !$0.isEmpty } ?? ""
}
