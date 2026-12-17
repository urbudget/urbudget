import Foundation

/// Spending with no category yet, as YNAB's "This needs a category" (desktop/src/uncategorized.ts):
/// the engine's line rule (ledger::needs_category), for a row's label and the register's chip.
/// Only money leaving the budget needs one: money coming in with none is income for Unassigned, and
/// a transfer between budget accounts needs none. Categories named "Uncategorized" (YNAB's) count
/// as none, and a starting balance never needs one. How many need one, and which, is never counted
/// here: it's the engine's one set (`needsCategory`, attention.rs), as `Counts`.
struct Uncategorized {
    private var onBudget: [String: Bool] = [:]
    private var placeholders: Set<String> = ["local-uncategorized"]
    private let today: String

    /// The engine's Needs-a-category set through a day (`needsCategory`): how many transactions,
    /// how much they spend, how many per budget account, and which.
    struct Counts: Equatable, Sendable {
        var total = 0
        var amount: Int64 = 0
        var byAccount: [String: Int] = [:]
        var ids: [String] = []
        /// The day it's counted through.
        var day = ""

        init(total: Int = 0, amount: Int64 = 0, byAccount: [String: Int] = [:], ids: [String] = [], day: String = "") {
            self.total = total; self.amount = amount; self.byAccount = byAccount; self.ids = ids; self.day = day
        }

        /// The engine's reply to `needsCategory`.
        init(read: JSON) {
            var byAccount: [String: Int] = [:]
            if case .object(let counts) = read["byAccount"] {
                for (account, count) in counts { byAccount[account] = Int(count.int) }
            }
            self.init(total: Int(read.long("count")), amount: read.long("amount"), byAccount: byAccount,
                      ids: read.rows("transactions").map { $0.text("transactionId") }, day: read.text("asOfDate"))
        }
    }

    init(budget: JSON, today: String = Dates.today) {
        self.today = today
        for account in budget.rows("accounts") {
            onBudget[account.text("id")] = account.text("kind") != "tracking" && account.flag("onBudget", true)
        }
        for category in budget.rows("categories") {
            let name = category.text("name")
            if name == "Uncategorized" || name == "Uncategorized Transactions" { placeholders.insert(category.text("id")) }
        }
    }

    private func optionalText(_ value: JSON, _ key: String) -> String? {
        let text = value.text(key)
        return text.isEmpty ? nil : text
    }

    /// Whether the line was left for Unassigned on purpose (income), as desktop's leftUnassigned.
    private func leftUnassigned(_ t: JSON, _ s: JSON, single: Bool) -> Bool {
        if !s["unassigned"].isNull { return s["unassigned"].bool }
        let source = s["source"].isObject ? s["source"] : (single ? t["source"] : .null)
        let name = source.text("category_name")
        return name == "Inflow: Ready to Assign" || name == "Inflow: To be Budgeted" || t.text("payee") == "Reconciliation adjustment"
    }

    /// The line's amount seen from the budget, or nil when it moves nothing across the budget's
    /// edge: a tracking account's own line, or a move between two accounts on the same side.
    private func budgetAmount(_ t: JSON, _ s: JSON) -> Int64? {
        let selfSide = onBudget[t.text("accountId")] ?? false
        let line = s.long("amount")
        guard let peer = optionalText(s, "transferAccountId") ?? optionalText(t, "transferAccountId") else { return selfSide ? line : nil }
        let other = onBudget[peer] ?? false
        return selfSide == other ? nil : (selfSide ? line : -line)
    }

    /// An opening entry as imports mark it (ledger::starting_balance): Unassigned's, never spending.
    private func startingBalance(_ t: JSON) -> Bool {
        let payee = t["parentPayee"].isNull ? t.text("payee") : t.text("parentPayee")
        let splits = t.rows("splits")
        return t.flag("startingBalance") && payee == "Starting Balance" && optionalText(t, "transferAccountId") == nil && !splits.isEmpty
            && splits.allSatisfy { optionalText($0, "categoryId") == nil && optionalText($0, "transferAccountId") == nil && $0["unassigned"] != .bool(false) }
    }

    /// How much a line spends with no category: its money out, seen from the budget, or 0.
    func missing(_ t: JSON, _ s: JSON) -> Int64 {
        if t.text("date") > today || startingBalance(t) { return 0 }
        guard let amount = budgetAmount(t, s), amount < 0 else { return 0 }
        let none: Bool
        if let category = optionalText(s, "categoryId") {
            none = placeholders.contains(category)
        } else {
            none = !leftUnassigned(t, s, single: t["splits"].array.count == 1)
        }
        return none ? -amount : 0
    }

    func needs(_ t: JSON, _ s: JSON) -> Bool { missing(t, s) > 0 }

    /// Whether a line is Unassigned's, as ledger::classify's income: no category and no transfer of
    /// its own, and money into the budget, or money out taken from Unassigned on purpose. Money in
    /// needs no mark for it: imports, bank texts and the assistant leave income with none, so a
    /// test of the `unassigned` mark alone calls their income uncategorized.
    func unassigned(_ t: JSON, _ s: JSON) -> Bool {
        guard optionalText(s, "categoryId") == nil, optionalText(s, "transferAccountId") == nil else { return false }
        guard let amount = budgetAmount(t, s) else { return s.flag("unassigned") }
        return amount >= 0 || leftUnassigned(t, s, single: t["splits"].array.count == 1)
    }

    func needs(_ t: JSON) -> Bool { t.rows("splits").contains { missing(t, $0) > 0 } }
}
