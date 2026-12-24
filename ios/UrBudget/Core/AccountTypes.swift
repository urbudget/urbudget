import Foundation
import Observation

/// Account types' names and symbols, and the account fields the app reads as they're stored. What
/// an account's type is, what it's for and where it's listed are the engine's (`AccountsRead`).
enum AccountTypes {
    /// Each type's id (stored) and its name in the app's language.
    static let all: [(id: String, label: String)] = [
        ("checking", String(localized: "Checking")), ("savings", String(localized: "Savings")), ("cash", String(localized: "Cash")),
        ("creditCard", String(localized: "Credit card")), ("lineOfCredit", String(localized: "Line of credit")),
        ("investment", String(localized: "Investment")), ("termDeposit", String(localized: "Term deposits")), ("retirement", String(localized: "Retirement")),
        ("mortgage", String(localized: "Mortgage")), ("autoLoan", String(localized: "Auto loan")),
        ("studentLoan", String(localized: "Student loan")), ("personalLoan", String(localized: "Personal loan")),
        ("medicalDebt", String(localized: "Medical debt")), ("property", String(localized: "Property")),
        ("vehicle", String(localized: "Vehicle")), ("receivable", String(localized: "Receivable")),
        ("otherAsset", String(localized: "Other asset")), ("otherDebt", String(localized: "Other debt")),
    ]
    static func label(_ type: String) -> String { all.first { $0.id == type }?.label ?? type }

    /// Tracking accounts can opt out of net worth; nothing else does.
    static func onBudget(_ account: JSON) -> Bool {
        if account.text("kind") == "tracking" {
            return account.text("accountType") == "termDeposit" && account.flag("onBudget")
        }
        return account.flag("onBudget", true)
    }

    static func inNetWorth(_ account: JSON) -> Bool { account["netWorth"] != .bool(false) }

    /// A credit account's limit in cents, or nil when it has none. Android and the desktop keep it
    /// in the same `creditLimit` key.
    static func creditLimit(_ account: JSON) -> Int64? {
        let limit = account.long("creditLimit")
        return limit > 0 ? limit : nil
    }

    /// A typed credit limit in cents: nil when blank, refused unless it's above zero.
    static func parseCreditLimit(_ text: String) throws -> Int64? {
        guard !text.trimmingCharacters(in: .whitespaces).isEmpty else { return nil }
        let limit = try Money.parse(text)
        guard limit > 0 else { throw AppError(String(localized: "Enter a credit limit above zero, or leave it blank.")) }
        return limit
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
        case "termDeposit": return "calendar.badge.clock"
        case "receivable", "personalLoan": return "hand.raised"
        case "medicalDebt": return "cross.case"
        case "otherDebt": return "doc.text"
        default: return kind == "credit" ? "creditcard" : kind == "tracking" ? "chart.pie" : "building.columns"
        }
    }
}

/// What every account is for, as the engine works it out (the `accountView` read, accounts.rs): its
/// type, its section, whether its money is in the budget, whether it pays or receives a card
/// payment, whether a purchase starts in it and whether it can have loan details; the sections in
/// order, and each type's kind. The app shows these; it doesn't decide them.
struct AccountsRead: Equatable, Sendable {
    struct Account: Equatable, Sendable {
        var id: String
        /// Its type: the one chosen, else an import's, else a guess from its kind (a tracking
        /// account's by its balance's sign).
        var type: String
        var kind: String
        /// cash, credit, tracking or closed.
        var section: String
        var archived: Bool
        var onBudget: Bool
        var inNetWorth: Bool
        /// Open, cash and in the budget: a card can be paid from it.
        var paymentSource: Bool
        /// Open, credit, in the budget and with its payment category: the card payment shortcut pays it.
        var cardDestination: Bool
        /// Open and in the budget: an ordinary purchase can start in it.
        var purchaseEligible: Bool
        /// It offers loan details: a tracked debt of a loan type, or any account with details saved.
        var loanCapable: Bool
        /// The type its form opens on: `type` when that type is of its kind, else the guess from its
        /// kind alone, so an edit never moves its history into or out of the budget.
        var editingType: String
        var hasTerms: Bool
        /// The reports' accounts filter group: budget, tracking or closed.
        var reportGroup = ""
    }

    /// A section of the accounts list, its accounts in their saved order.
    struct Section: Equatable, Sendable {
        var id: String
        var accountIds: [String]
    }

    /// What a type makes an account: its kind, whether it's money owed, and whether it can have
    /// loan details (a debt tracked outside the budget).
    struct TypeRule: Equatable, Sendable {
        var kind: String
        var liability: Bool
        var loan: Bool
    }

    var accounts: [Account]
    /// Cash, Credit, Tracking, Closed; one without accounts is left out.
    var sections: [Section]
    /// Where an ordinary purchase starts, for the context it was read with; nil when none qualifies.
    var purchaseDefault: String?
    var types: [String: TypeRule]
    private var places: [String: Int]

    init(_ read: JSON) {
        accounts = read.rows("accounts").map { a in
            Account(id: a.text("id"), type: a.text("accountType"), kind: a.text("kind"), section: a.text("section"),
                    archived: a.flag("archived"), onBudget: a.flag("onBudget"), inNetWorth: a.flag("inNetWorth"),
                    paymentSource: a.flag("paymentSource"), cardDestination: a.flag("cardDestination"),
                    purchaseEligible: a.flag("purchaseEligible"), loanCapable: a.flag("loanCapable"),
                    editingType: a.text("editingType"), hasTerms: a.flag("hasTerms"), reportGroup: a.text("reportGroup"))
        }
        sections = read.rows("sections").map { Section(id: $0.text("section"), accountIds: $0["accountIds"].array.map(\.string)) }
        purchaseDefault = read["purchaseDefault"].isNull ? nil : read.text("purchaseDefault")
        var types: [String: TypeRule] = [:]
        for t in read.rows("types") { types[t.text("type")] = TypeRule(kind: t.text("kind"), liability: t.flag("liability"), loan: t.flag("loan")) }
        self.types = types
        places = Dictionary(accounts.enumerated().map { ($1.id, $0) }, uniquingKeysWith: { first, _ in first })
    }

    func account(_ id: String) -> Account? { places[id].map { accounts[$0] } }
}

/// The engine's `accountView` for the open budget, read once for each of its snapshots and kept
/// while it stands: every page that shows what an account is for reads it here. A page shows the
/// last one read while the next is read, and the types' rules, which no budget changes, stay
/// from the first read on.
@MainActor @Observable final class AccountsKeep {
    static let shared = AccountsKeep()

    private var read: (owner: String?, version: Int, value: AccountsRead)?
    /// Each type's kind, whether it's owed and whether it can be a loan.
    private(set) var types: [String: AccountsRead.TypeRule] = [:]
    @ObservationIgnored private var reading: (owner: String?, version: Int, task: Task<AccountsRead?, Never>)?

    /// The last read for the open budget, of this snapshot or an earlier one.
    func latest(_ store: BudgetStore) -> AccountsRead? {
        guard let read, read.owner == store.pageOwner else { return nil }
        return read.value
    }

    /// The read for exactly the snapshot shown, if it has been made.
    func current(_ store: BudgetStore) -> AccountsRead? {
        guard let read, read.owner == store.pageOwner, read.version == store.version else { return nil }
        return read.value
    }

    /// The read for the snapshot shown: kept, or read once however many pages ask at the same time.
    /// Nil when the engine couldn't say.
    @discardableResult
    func load(_ store: BudgetStore) async -> AccountsRead? {
        if let known = current(store) { return known }
        let (owner, version) = (store.pageOwner, store.version)
        let task: Task<AccountsRead?, Never>
        if let reading, reading.owner == owner, reading.version == version {
            task = reading.task
        } else {
            task = Task { (try? await store.query("accountView")).map(AccountsRead.init) }
            reading = (owner, version, task)
        }
        let value = await task.value
        if let value, owner == store.pageOwner, version == store.version {
            if read?.owner != owner || read?.version != version || read?.value != value { read = (owner, version, value) }
            if types != value.types { types = value.types }
        }
        if reading?.owner == owner && reading?.version == version { reading = nil }
        return value
    }

    /// The account an ordinary purchase in a form opened for `scope` (a register's, a widget's
    /// account) starts in, as the engine picks it (accounts.rs `purchase_account`).
    func purchaseDefault(_ store: BudgetStore, scope: String) async -> String? {
        guard !scope.isEmpty else { return await load(store)?.purchaseDefault }
        let read = try? await store.query("accountView", ["purchase": ["scope": .string(scope)]])
        return read.flatMap { $0["purchaseDefault"].isNull ? nil : $0.text("purchaseDefault") }
    }
}

/// What an account row marks: transactions waiting for approval, and spending that needs a
/// category, by the budget account it spends: the engine's one set (`needs`, NeedsCategoryKeep).
struct AccountBadges {
    var approvals: [String: Int] = [:]
    var uncategorized: [String: Int] = [:]

    init(budget: JSON, needs: Uncategorized.Counts?) {
        for t in budget.rows("transactions") where t["approved"] == .bool(false) {
            for id in RegisterIndex.accountIds(t) { approvals[id, default: 0] += 1 }
        }
        uncategorized = needs?.byAccount ?? [:]
    }
}
