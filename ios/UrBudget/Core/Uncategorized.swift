import Foundation

/// Spending with no category yet, as YNAB's "This needs a category": the engine's one set
/// (`needsCategory`, attention.rs), as `Counts` through a day and `lines` for the register's chips.
/// Only money leaving the budget needs one: money coming in with none is income for Unassigned, and
/// a transfer between budget accounts needs none. Here, only whether a line with no category is
/// Unassigned's (`unassigned`), for its label.
struct Uncategorized {
    private var onBudget: [String: Bool] = [:]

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

    /// The lines that need a category in the engine's reply to `needsCategory`, by transaction id
    /// (each line by its split index).
    static func lines(_ read: JSON) -> [String: Set<Int>] {
        var lines: [String: Set<Int>] = [:]
        for t in read.rows("transactions") {
            lines[t.text("transactionId"), default: []].formUnion(t.rows("lines").map { Int($0.long("ordinal")) })
        }
        return lines
    }

    init(budget: JSON) {
        for account in budget.rows("accounts") {
            onBudget[account.text("id")] = account.text("kind") != "tracking" && account.flag("onBudget", true)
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

    /// Whether a line is Unassigned's, as ledger::classify's income: no category and no transfer of
    /// its own, and money into the budget, or money out taken from Unassigned on purpose. Money in
    /// needs no mark for it: imports, bank texts and the assistant leave income with none, so a
    /// test of the `unassigned` mark alone calls their income uncategorized.
    func unassigned(_ t: JSON, _ s: JSON) -> Bool {
        guard optionalText(s, "categoryId") == nil, optionalText(s, "transferAccountId") == nil else { return false }
        guard let amount = budgetAmount(t, s) else { return s.flag("unassigned") }
        return amount >= 0 || leftUnassigned(t, s, single: t["splits"].array.count == 1)
    }
}
