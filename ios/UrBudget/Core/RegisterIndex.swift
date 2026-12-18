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
        var categories: Set<String>
        var flag: String
        /// The flag each of its accounts' registers shows for it (`registerFlag`): a transfer seen
        /// from the account it goes to carries that side's own, which is the one Flag writes there.
        var accountFlags: [String: String]
        /// What a search looks in (payee, memo, date, accounts, categories and splits, the amount),
        /// folded once here, a line each, so a search is plain substring matching: quick enough to
        /// run as it's typed on the main thread.
        var search: String
        var receivingSearch: [String: String] = [:]
        /// Which lines need a category (desktop's uncategorized rule), by split index.
        var needsCategory: Set<Int>
        /// As spending: how much of it has come back, or nil when it can't be reimbursed.
        var reimbursed: Reimbursements.Status? = nil
        /// Money in that pays something back.
        var reimbursement = false
        /// Each categorized line's category with the subcategory it counts under there (`pair`; none for a plain line).
        var pairs: Set<String> = []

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
        /// when set, it is what matches, and only the ids and the account narrow it here.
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

    /// A line's category and subcategory as `Entry.pairs` keeps them.
    static func pair(_ category: String, _ child: String?) -> String { "\(category)\u{0}\(child ?? "")" }

    let entries: [Entry]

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

    /// Text as a search compares it: case and accents aside.
    static func folded(_ text: String) -> String {
        text.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: nil)
    }

    func matching(_ filter: Filter) -> [Entry] {
        if filter.invalidAmount { return [] }
        if let scope = filter.scope, scope.isEmpty { return [] }
        var found = filter.matched.map { matched in
            entries.filter { row in
                matched.receipts.contains(row.id)
                    && (filter.only.isEmpty || filter.only.contains(row.id))
                    && (filter.scope?.contains(row.id) ?? true)
                    && (filter.account.isEmpty || row.accountAmounts[filter.account] != nil)
            }
        } ?? ownMatches(filter)
        switch filter.order {
        case "oldest": found.sort { $0.date < $1.date }
        case "amount": found.sort { $0.amount(for: filter.account) < $1.amount(for: filter.account) }
        case "payee": found.sort { $0.payeeOrder < $1.payeeOrder }
        default: found.sort { $0.date != $1.date ? $0.date > $1.date : $0.created > $1.created }
        }
        return found
    }

    /// The register's own filter, where the shared matcher isn't asked (no filters, or an engine
    /// without it).
    private func ownMatches(_ filter: Filter) -> [Entry] {
        // Search's chips only the matcher reads: without it, nothing rather than more.
        if !filter.terms.isEmpty { return [] }
        let terms = filter.search.split(whereSeparator: \.isWhitespace).map { Self.folded(String($0)) }
        return entries.filter { row in
            if !filter.only.isEmpty && !filter.only.contains(row.id) { return false }
            if let scope = filter.scope, !scope.contains(row.id) { return false }
            if !filter.account.isEmpty && row.accountAmounts[filter.account] == nil { return false }
            let statuses = filter.account.isEmpty ? [row.status] : row.accountStatuses[filter.account] ?? []
            switch filter.status {
            case "": break
            case "approval": if row.approved { return false }
            case "notReconciled": if statuses.contains("reconciled") { return false }
            default: if !statuses.contains(filter.status) { return false }
            }
            if !filter.category.isEmpty && !row.categories.contains(filter.category) { return false }
            // A child narrows its own category's lines, never widens: without a category it finds nothing.
            if !filter.subcategory.isEmpty {
                let child = filter.subcategory == SubcategoryChoice.plainKey ? nil : filter.subcategory
                if !row.pairs.contains(Self.pair(filter.category, child)) { return false }
            }
            if !filter.flag.isEmpty {
                // The flag the register's rows show: in an account's, that account's side of it.
                let flag = row.flag(for: filter.account)
                switch filter.flag {
                case "__any": if flag.isEmpty { return false }
                case "__none": if !flag.isEmpty { return false }
                default: if flag != filter.flag { return false }
                }
            }
            if !filter.from.isEmpty && row.date < filter.from || !filter.through.isEmpty && row.date > filter.through { return false }
            // Amounts match by size, so a range finds outflows and inflows alike, as on the desktop.
            let size = row.amount(for: filter.account).magnitude
            if let minimum = filter.minimum, size < minimum.magnitude { return false }
            if let maximum = filter.maximum, size > maximum.magnitude { return false }
            // Every word must appear in some field. The fields are a line each, and a word has no
            // line break in it, so a word never matches across two of them.
            let text = row.receivingSearch[filter.account] ?? row.search
            return terms.allSatisfy { text.contains($0) }
        }
    }

    init(budget: JSON) {
        let currency = budget.text("currency")
        var accounts: [String: String] = [:]
        for a in budget.rows("accounts") { accounts[a.text("id")] = a.text("name") }
        var categories: [String: String] = [:]
        for c in budget.rows("categories") { categories[c.text("id")] = c.text("name") }
        // What a line is doesn't wait for its date: spending dated later needs a category too (the
        // counts wait until it has happened), as the engine and the desktop register say.
        let uncategorized = Uncategorized(budget: budget, today: "9999-12-31")
        // What has come back for each expense, added up once for every row.
        let reimbursements = Reimbursements(budget: budget)
        let moneyBack = Self.moneyBackWords()
        let children = SubcategoryIndex(budget: budget)
        entries = budget.rows("transactions").map { t in
            let splits = t.rows("splits")
            // The child each line counts under, where it holds (a stale or another category's counts as plain).
            let lineChildren: [Subcategory?] = splits.map { part in
                if case .valid(let child) = children.resolve(transaction: t, line: part) { return child }
                return nil
            }
            var pairs: Set<String> = []
            for (index, part) in splits.enumerated() where !part.text("categoryId").isEmpty {
                pairs.insert(Self.pair(part.text("categoryId"), lineChildren[index]?.id))
            }
            let accountIds = Self.accountIds(t)
            var needs: Set<Int> = []
            var tags: Set<String> = []
            for (index, part) in splits.enumerated() {
                // A category wins over a mark left from before it was given one.
                if uncategorized.unassigned(t, part) { tags.insert(Unassigned) }
                let category = part.text("categoryId")
                if !category.isEmpty { tags.insert(category) }
                // "Uncategorized" means what desktop counts: money leaving the budget with no category.
                if uncategorized.needs(t, part) { tags.insert(NeedsCategory); needs.insert(index) }
            }
            let amount = t.long("amount")
            var amounts: [String: Int64] = [:]
            var statuses: [String: [String]] = [:]
            var flags: [String: String] = [:]
            for id in accountIds {
                amounts[id] = registerAmount(t, account: id)
                statuses[id] = registerStatuses(t, account: id)
                flags[id] = registerFlag(t, account: id)
            }
            let splitWords = splits.enumerated().map { index, part in
                "\(categories[part.text("categoryId")] ?? "") \(lineChildren[index]?.name ?? "") \(part.text("memo")) \(part.text("payee"))"
            }.joined(separator: " ")
            let reimbursed = reimbursements.status(t), reimbursement = reimbursements.isReimbursement(t)
            // The words its money-back label says, on every side, as the shared matcher reads them.
            var labelWords: [String] = []
            if let reimbursed, reimbursed != Reimbursements.Status.none { labelWords.append(moneyBack.reimbursed) }
            if reimbursement { labelWords.append(moneyBack.reimbursement) }
            func search(_ account: String, _ amount: Int64) -> String {
                let size = Int64(amount.magnitude)
                return Self.folded(([t.text("payee"), registerMemo(t, account: account), t.text("date"),
                                     accounts[t.text("accountId")] ?? "", accounts[t.text("transferAccountId")] ?? "",
                                     splitWords, Money.editable(size), exactMoney(size, currency)] + labelWords).joined(separator: "\n"))
            }
            var receivingSearch: [String: String] = [:]
            for (account, value) in amounts where account != t.text("accountId") {
                receivingSearch[account] = search(account, value)
            }
            return Entry(
                transaction: t, id: t.text("id"), date: t.text("date"), created: t.text("createdAt"),
                payeeOrder: t.text("payee").lowercased(), amount: amount, accountAmounts: amounts, status: t.text("status"),
                accountStatuses: statuses, approved: t.flag("approved", true), categories: tags, flag: t.text("flag"),
                accountFlags: flags,
                search: search("", amount), receivingSearch: receivingSearch,
                needsCategory: needs, reimbursed: reimbursed, reimbursement: reimbursement, pairs: pairs)
        }
    }

    /// The words a row's money-back label says (Request 57: "Reimbursed" on spending with money
    /// back, in full or in part, and "Reimbursement" on money in that pays something back), in the
    /// app's language and in English, as the shared matcher reads them (matcher.rs `Labels`), for
    /// the register's own filter where the matcher isn't asked. A line each.
    static func moneyBackWords() -> (reimbursed: String, reimbursement: String) {
        let part = String(localized: "\("") reimbursed").trimmingCharacters(in: .whitespaces)
        return ([String(localized: "Reimbursed"), part, "Reimbursed"].joined(separator: "\n"),
                [String(localized: "Reimbursement"), "Reimbursement"].joined(separator: "\n"))
    }
}

/// Money that comes back for something paid (crates/urbudget-core/src/reimburse.rs): money in whose
/// lines name the expense they pay back (`"reimburses"`). Nothing is written on the expense, so
/// what it has had back is the sum of the lines naming it, worked out here once per budget. A link
/// counts only while the expense it names is in the budget and can still be paid back: deleting the
/// expense (or making it a transfer) leaves the link inert, and undoing that brings it back.
struct Reimbursements: Sendable {
    /// The line field naming the expense a line pays back.
    static let link = "reimburses"

    /// How much of an expense that can be reimbursed has come back.
    enum Status: Equatable, Hashable, Sendable {
        case none
        /// Part of it, this much.
        case partial(Int64)
        case full

        init(spent: Int64, reimbursed: Int64) {
            if reimbursed <= 0 { self = .none } else if reimbursed >= spent { self = .full } else { self = .partial(reimbursed) }
        }
    }

    /// What has come back for each expense, by its id.
    let returned: [String: Int64]
    /// The accounts whose money is in the budget.
    private let budgetAccounts: Set<String>
    /// The expenses in the budget that can be paid back, by id: what a link must name to count.
    private let payable: [String: JSON]

    init(budget: JSON) {
        let accounts = Set(budget.rows("accounts").filter(AccountTypes.onBudget).map { $0.text("id") })
        budgetAccounts = accounts
        let transactions = budget.rows("transactions")
        // Looked up once here, not searched for line by line.
        var payable: [String: JSON] = [:]
        for t in transactions where Self.eligible(t, accounts: accounts) { payable[t.text("id")] = t }
        self.payable = payable
        var returned: [String: Int64] = [:]
        for t in transactions where Self.canReturn(t, accounts: accounts) {
            let id = t.text("id")
            for line in t.rows("splits") {
                if let expense = Self.link(line), expense != id, payable[expense] != nil { returned[expense, default: 0] += line.long("amount") }
            }
        }
        self.returned = returned
    }

    private static func canReturn(_ t: JSON, accounts: Set<String>) -> Bool {
        t.text("transferAccountId").isEmpty && accounts.contains(t.text("accountId")) && !writtenByApp(t)
    }

    /// The expense a line names, live or not.
    private static func link(_ line: JSON) -> String? {
        guard line.long("amount") > 0, line.text("transferAccountId").isEmpty else { return nil }
        let id = line.text(link)
        return id.isEmpty ? nil : id
    }

    /// The expenses a transaction pays back, each once, in the order its lines name them: those
    /// still in the budget that can still be paid back.
    func paysBack(_ t: JSON) -> [String] {
        guard Self.canReturn(t, accounts: budgetAccounts) else { return [] }
        let own = t.text("id")
        var seen: Set<String> = []
        return t.rows("splits").compactMap(Self.link).filter { $0 != own && payable[$0] != nil && seen.insert($0).inserted }
    }

    /// Whether a transaction pays something back, wholly or in part.
    func isReimbursement(_ t: JSON) -> Bool { !paysBack(t).isEmpty }

    /// A spending the budget has that can be paid back, by its id.
    func expense(_ id: String) -> JSON? { payable[id] }

    /// What an expense spent that can come back: its money-out lines that aren't transfers.
    static func spent(_ t: JSON) -> Int64 {
        t.rows("splits").filter { $0.long("amount") < 0 && $0.text("transferAccountId").isEmpty }.reduce(0) { $0 - $1.long("amount") }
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

    /// Money the app wrote rather than the person: a broker's values, and starting balances.
    static func writtenByApp(_ t: JSON) -> Bool {
        if !t["investment"].isNull { return true }
        // A starting balance as ledger::starting_balance tells one: marked, and named so.
        var payee = t.text("payee")
        if case .string(let parent) = t["parentPayee"] { payee = parent }
        let lines = t.rows("splits")
        return t.flag("startingBalance") && payee == "Starting Balance" && t.text("transferAccountId").isEmpty && !lines.isEmpty
            && lines.allSatisfy { $0.text("categoryId").isEmpty && $0.text("transferAccountId").isEmpty && $0["unassigned"] != .bool(false) }
    }

    /// Whether a transaction can be paid back: money out of a budget account, by the person, to a
    /// category or Unassigned, not a transfer.
    func eligible(_ t: JSON) -> Bool { Self.eligible(t, accounts: budgetAccounts) }

    private static func eligible(_ t: JSON, accounts: Set<String>) -> Bool {
        t.text("transferAccountId").isEmpty && accounts.contains(t.text("accountId")) && !writtenByApp(t)
            && t.long("amount") < 0 && spent(t) > 0
    }

    /// How much of it has come back, or nil when it can't be reimbursed.
    func status(_ t: JSON) -> Status? {
        guard eligible(t) else { return nil }
        return Status(spent: Self.spent(t), reimbursed: returned[t.text("id")] ?? 0)
    }

    /// What the transaction editor says of one saved transaction: as spending, how much of it has
    /// come back; as money back, the spending it pays back.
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

        init(budget: JSON, transaction id: String) {
            guard let t = budget.row("transactions", id: id) else { return }
            let all = Reimbursements(budget: budget)
            spent = Reimbursements.spent(t)
            status = all.status(t)
            pays = all.paysBack(t).compactMap { expense in all.expense(expense).map { Paid(id: expense, expense: $0) } }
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
