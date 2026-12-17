import Foundation

/// Account types as the desktop reads them (desktop/src/accounts.ts): the type chosen, else the
/// type a YNAB import gave the account, else a guess from its kind, tracking accounts by the sign
/// of their balance. The type sets the kind; a kind is never changed by reading a type.
enum AccountTypes {
    /// Each type's id (stored) and its name in the app's language.
    static let all: [(id: String, label: String)] = [
        ("checking", String(localized: "Checking")), ("savings", String(localized: "Savings")), ("cash", String(localized: "Cash")),
        ("creditCard", String(localized: "Credit card")), ("lineOfCredit", String(localized: "Line of credit")),
        ("investment", String(localized: "Investment")), ("retirement", String(localized: "Retirement")),
        ("mortgage", String(localized: "Mortgage")), ("autoLoan", String(localized: "Auto loan")),
        ("studentLoan", String(localized: "Student loan")), ("personalLoan", String(localized: "Personal loan")),
        ("medicalDebt", String(localized: "Medical debt")), ("property", String(localized: "Property")),
        ("vehicle", String(localized: "Vehicle")), ("receivable", String(localized: "Receivable")),
        ("otherAsset", String(localized: "Other asset")), ("otherDebt", String(localized: "Other debt")),
    ]
    private static let known = Set(all.map(\.id))
    private static let liabilities: Set<String> = ["creditCard", "lineOfCredit", "mortgage", "autoLoan", "studentLoan", "personalLoan", "medicalDebt", "otherDebt"]

    static func kind(for type: String) -> String {
        switch type {
        case "checking", "savings", "cash": return "cash"
        case "creditCard", "lineOfCredit": return "credit"
        default: return "tracking"
        }
    }

    static func isLiability(_ type: String) -> Bool { liabilities.contains(type) }

    /// What a new account starts with: for a card or loan, what's owed is debt whichever sign it
    /// was typed with (300 or -300 owed is -300), so a minus sign left off doesn't make it a
    /// credit. An account being edited keeps the sign typed.
    static func openingBalance(_ typed: Int64, type: String, new: Bool) -> Int64 {
        new && isLiability(type) ? -Int64(typed.magnitude) : typed
    }

    static func label(_ type: String) -> String { all.first { $0.id == type }?.label ?? type }

    /// The account's type, as accounts.ts's accountType reads it.
    static func infer(_ account: JSON, balance: Int64? = nil) -> String {
        let chosen = account.text("accountType")
        if known.contains(chosen) { return chosen }
        let imported = account["source"]["type"].string
        if imported == "otherLiability" { return "otherDebt" }
        if known.contains(imported) { return imported }
        switch account.text("kind") {
        case "credit": return "creditCard"
        case "cash": return "checking"
        default: return (balance ?? account.long("openingBalance")) < 0 ? "otherDebt" : "otherAsset"
        }
    }

    /// The type an account form starts with. A type of another kind than the stored one falls back
    /// to the guess from the kind alone, so editing never moves history into or out of the budget.
    static func forEditing(_ account: JSON, balance: Int64) -> String {
        let selected = infer(account, balance: balance)
        if kind(for: selected) == account.text("kind") { return selected }
        return infer(["kind": .string(account.text("kind")), "openingBalance": .int(account.long("openingBalance"))], balance: balance)
    }

    /// Tracking accounts can opt out of net worth; nothing else does.
    static func inNetWorth(_ account: JSON) -> Bool { account["netWorth"] != .bool(false) }

    /// Whether the account's money is in the budget.
    static func onBudget(_ account: JSON) -> Bool { account.text("kind") != "tracking" && account["onBudget"] != .bool(false) }

    /// A credit account's limit in cents, or nil when it has none. Android and the desktop keep it
    /// in the same `creditLimit` key.
    static func creditLimit(_ account: JSON) -> Int64? {
        let limit = account.long("creditLimit")
        return limit > 0 ? limit : nil
    }

    /// What's left to spend on a credit account with a limit: the limit plus the balance, which is
    /// negative while money is owed (a 10,000.00 limit with -1,545.00 leaves 8,455.00).
    static func creditLeft(_ account: JSON, balance: Int64) -> Int64? {
        guard account.text("kind") == "credit", let limit = creditLimit(account) else { return nil }
        let (left, overflow) = limit.addingReportingOverflow(balance)
        return overflow ? nil : left
    }

    /// A typed credit limit in cents: nil when blank, refused unless it's above zero.
    static func parseCreditLimit(_ text: String) throws -> Int64? {
        guard !text.trimmingCharacters(in: .whitespaces).isEmpty else { return nil }
        let limit = try Money.parse(text)
        guard limit > 0 else { throw AppError(String(localized: "Enter a credit limit above zero, or leave it blank.")) }
        return limit
    }

    /// Sets an account's credit limit, or removes the key when there's none; its other fields stay as they are.
    static func setCreditLimit(_ limit: Int64?, account id: String, in budget: inout JSON) {
        var rows = budget["accounts"].array
        guard let index = rows.firstIndex(where: { $0.text("id") == id }) else { return }
        if let limit { rows[index]["creditLimit"] = .int(limit) } else { rows[index].remove("creditLimit") }
        budget["accounts"] = .array(rows)
    }

    /// The words under an account's name.
    static func typeLabel(_ account: JSON) -> String {
        let chosen = account.text("accountType")
        if known.contains(chosen) { return label(chosen) }
        switch account.text("kind") {
        case "credit": return String(localized: "Credit card")
        case "tracking": return String(localized: "Tracking")
        default: return String(localized: "Cash")
        }
    }

    /// An SF Symbol for the type, as the desktop's accounts list draws them.
    static func symbol(type: String, kind: String) -> String {
        switch type {
        case "checking": return "building.columns"
        case "savings": return "banknote"
        case "cash": return "dollarsign.circle"
        case "creditCard", "lineOfCredit": return "creditcard"
        case "mortgage", "property": return "house"
        case "autoLoan", "vehicle": return "car"
        case "studentLoan": return "graduationcap"
        case "investment", "retirement": return "chart.line.uptrend.xyaxis"
        case "receivable", "personalLoan": return "hand.raised"
        case "medicalDebt": return "cross.case"
        case "otherDebt": return "doc.text"
        default: return kind == "credit" ? "creditcard" : kind == "tracking" ? "chart.pie" : "building.columns"
        }
    }

    /// The accounts with `id` moved next to `neighbour` (after it when `after`).
    static func move(_ accounts: [JSON], id: String, neighbour: String, after: Bool) -> [JSON] {
        guard id != neighbour, let moving = accounts.first(where: { $0.text("id") == id }) else { return accounts }
        var rest = accounts.filter { $0.text("id") != id }
        guard let at = rest.firstIndex(where: { $0.text("id") == neighbour }) else { return accounts }
        rest.insert(moving, at: at + (after ? 1 : 0))
        return rest
    }
    // MARK: What an account is for (brief 02; crates/urbudget-core/src/accounts.rs is the reference)

    /// Where the accounts list shows an account: Closed when archived, else by its stored kind.
    static func section(_ account: JSON) -> String { account.flag("archived") ? "closed" : account.text("kind") }

    /// An open account whose money is in the budget: where an ordinary purchase can start.
    static func purchaseEligible(_ account: JSON) -> Bool { !account.flag("archived") && onBudget(account) }

    /// An account a card can be paid from: open, cash and in the budget.
    static func paymentSource(_ account: JSON) -> Bool { purchaseEligible(account) && account.text("kind") == "cash" }

    /// The accounts that have a payment category (by `paymentAccountId`).
    static func paymentAccounts(_ budget: JSON) -> Set<String> {
        Set(budget.rows("categories").map { $0.text("paymentAccountId") }.filter { !$0.isEmpty })
    }

    /// A card the payment shortcut can pay: open, credit, in the budget and with its payment category.
    static func cardDestination(_ account: JSON, paymentAccounts: Set<String>) -> Bool {
        purchaseEligible(account) && account.text("kind") == "credit" && paymentAccounts.contains(account.text("id"))
    }

    /// The accounts a card can be paid from, in their saved order; none when the card can't take a payment.
    static func paymentSources(_ budget: JSON, card: JSON) -> [JSON] {
        guard cardDestination(card, paymentAccounts: paymentAccounts(budget)) else { return [] }
        return budget.rows("accounts").filter { paymentSource($0) && $0.text("id") != card.text("id") }
    }

    /// The saved order with `id` moved next to `neighbour` (after it when `after`), changing only the
    /// places its own section's accounts hold. Nil when it isn't a move: another section, an unknown
    /// account, itself, no change, or (with `shown`) a section whose order changed since the move began.
    static func moveWithinSection(_ accounts: [JSON], id: String, neighbour: String, after: Bool, shown: [String]? = nil) -> [JSON]? {
        guard id != neighbour, let moving = accounts.first(where: { $0.text("id") == id }),
              let next = accounts.first(where: { $0.text("id") == neighbour }), section(moving) == section(next) else { return nil }
        let home = section(moving)
        let slots = accounts.indices.filter { section(accounts[$0]) == home }
        let current = slots.map { accounts[$0].text("id") }
        if let shown, shown != current { return nil }
        var order = current.filter { $0 != id }
        guard let at = order.firstIndex(of: neighbour) else { return nil }
        order.insert(id, at: at + (after ? 1 : 0))
        guard order != current else { return nil }
        let byId = Dictionary(accounts.map { ($0.text("id"), $0) }, uniquingKeysWith: { first, _ in first })
        var result = accounts
        for (slot, account) in zip(slots, order) { result[slot] = byId[account]! }
        return result
    }

    /// The account an ordinary purchase starts in: the record's own, a valid draft's, an explicit
    /// scope's, then the one Save & add another just used; with none of those, the first open budget
    /// account as the sections show them, Cash then Credit. Nil when none qualifies: the person
    /// chooses or adds one. Tracking, closed and off-budget accounts are never chosen silently.
    static func purchaseAccount(_ accounts: [JSON], existing: String = "", draft: String = "", scope: String = "", previous: String = "") -> String? {
        if !existing.isEmpty && accounts.contains(where: { $0.text("id") == existing }) { return existing }
        func open(_ id: String) -> String? { !id.isEmpty && accounts.contains { $0.text("id") == id && !$0.flag("archived") } ? id : nil }
        return open(draft) ?? open(scope) ?? open(previous)
            ?? (accounts.first { $0.text("kind") == "cash" && purchaseEligible($0) } ?? accounts.first { $0.text("kind") == "credit" && purchaseEligible($0) })?.text("id")
    }

    /// A new account's opening balance in signed cents from its typed size: owed is below zero and a
    /// positive balance above, whatever the typed sign; `signed` is as typed (accounts.rs signed_opening).
    static func signedOpening(_ entered: Int64, mode: String) -> Int64 {
        switch mode {
        case "owed": return entered == .min ? entered : -Int64(entered.magnitude)
        case "positive": return entered == .min ? .max : Int64(entered.magnitude)
        default: return entered
        }
    }
}

/// What an account row marks: transactions waiting for approval, and spending that needs a category.
struct AccountBadges {
    var approvals: [String: Int] = [:]
    var uncategorized: [String: Int] = [:]

    init(budget: JSON, today: String = Dates.today) {
        let checker = Uncategorized(budget: budget, today: today)
        let tracking = Set(budget.rows("accounts").filter { !AccountTypes.onBudget($0) }.map { $0.text("id") })
        for t in budget.rows("transactions") {
            let account = t.text("accountId")
            if t["approved"] == .bool(false) { approvals[account, default: 0] += 1 }
            var affected: Set<String> = []
            for s in t.rows("splits") where checker.needs(t, s) {
                let peer = s.text("transferAccountId").isEmpty ? t.text("transferAccountId") : s.text("transferAccountId")
                let owner = tracking.contains(account) ? peer : account
                if !owner.isEmpty { affected.insert(owner) }
            }
            for owner in affected { uncategorized[owner, default: 0] += 1 }
        }
    }
}
