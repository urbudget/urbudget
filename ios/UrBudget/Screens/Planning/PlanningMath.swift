import Foundation
import SwiftUI

// Presentation-side helpers for the planning screens, ported from Android's PlanningMath.kt.
// Projections, payments, rules and the payee list themselves run in the shared engine (loans.rs,
// schedules.rs, workflows.rs, payee_list.rs); these only prepare what the screens show.

// MARK: Schedules

/// How often a schedule repeats, in Android's words (MoreScreen.kt's frequencies); "never" is once.
enum ScheduleFrequency {
    static let all: [(id: String, label: String)] = [
        ("never", String(localized: "Once")), ("daily", String(localized: "Daily")), ("weekly", String(localized: "Weekly")),
        ("everyOtherWeek", String(localized: "Every other week")), ("every4Weeks", String(localized: "Every 4 weeks")),
        ("twiceAMonth", String(localized: "Twice a month")), ("monthly", String(localized: "Monthly")),
        ("everyOtherMonth", String(localized: "Every other month")), ("every3Months", String(localized: "Every 3 months")),
        ("every4Months", String(localized: "Every 4 months")), ("twiceAYear", String(localized: "Twice a year")),
        ("yearly", String(localized: "Yearly")), ("everyOtherYear", String(localized: "Every other year")),
    ]

    static func label(_ id: String) -> String {
        if id.isEmpty { return String(localized: "Once") }
        return all.first { $0.id == id }?.label ?? id
    }

    static func repeats(_ id: String) -> Bool { !id.isEmpty && id != "never" }
}

enum ScheduleMath {
    /// Schedules still to come, soonest first with paused ones after (Register.tsx's upcoming).
    /// A finished schedule has no next date and isn't listed.
    static func upcoming(_ schedules: [JSON]) -> [JSON] {
        schedules.filter { !$0.text("nextDate").isEmpty }.enumerated()
            .sorted { a, b in
                let x = (a.element.flag("paused") ? 1 : 0, a.element.text("nextDate"), a.offset)
                let y = (b.element.flag("paused") ? 1 : 0, b.element.text("nextDate"), b.offset)
                return x < y
            }
            .map(\.element)
    }

    /// The three dates after `nextDate`, by the engine's rule (`scheduleDates`), from `anchor`'s
    /// day; none for a schedule that doesn't repeat, or when they can't be read. Blocks while the
    /// service works it out (well under a millisecond).
    static func following(_ nextDate: String, anchor: String, frequency: String) -> [String] {
        guard ScheduleFrequency.repeats(frequency), Dates.day(nextDate) != nil else { return [] }
        let ask: JSON = ["nextDate": .string(nextDate), "anchorDate": .string(anchor), "frequency": .string(frequency), "count": 3]
        return (try? NativeCore.service("scheduleDates", ask))?["following"].array.map(\.string) ?? []
    }
}

// MARK: Loans

enum LoanMath {
    /// Thousandths of a percent as someone writes the rate: 5125 as "5.125", 5000 as "5".
    static func rateText(_ milli: Int64, decimal: String = ".") -> String {
        let whole = milli.magnitude / 1000
        var fraction = String(milli.magnitude % 1000)
        fraction = String(repeating: "0", count: 3 - fraction.count) + fraction
        while fraction.hasSuffix("0") { fraction.removeLast() }
        return (milli < 0 ? "-" : "") + String(whole) + (fraction.isEmpty ? "" : decimal + fraction)
    }

    // Both loan fields accept the budget decimal mark, an Arabic decimal
    // mark and a plain point. Grouping is ambiguous for percentages.
    private static func rateInput(_ text: String, decimal: String) -> String {
        var typed = Money.normalizedDigits(text).trimmingCharacters(in: .whitespaces)
        if typed.hasSuffix("%") || typed.hasSuffix("٪") { typed.removeLast() }
        return typed.trimmingCharacters(in: .whitespaces)
            .replacingOccurrences(of: "٫", with: ".")
            .replacingOccurrences(of: decimal, with: ".")
    }

    /// A typed annual rate ("5.25") in basis points: two decimals at most, from 0 to 1,000%.
    static func parseRate(_ text: String, decimal: String = Money.decimalMark()) throws -> Int64 {
        let typed = rateInput(text, decimal: decimal)
        if typed.isEmpty { return 0 }
        guard let value = try? Money.parse(typed, style: Money.Format(decimal: ".", group: "", symbol: "none")) else { throw AppError(String(localized: "Enter the interest rate as a percentage, like 5.25.")) }
        guard (0...100_000).contains(value) else { throw AppError(String(localized: "The interest rate must be from 0 to 1,000%.")) }
        return value
    }

    /// A dated rate change as typed ("5.125", or "5,125" with a comma decimal mark) in thousandths of
    /// a percent: up to three decimals, from 0 to 1,000% (Planning.tsx's parseRateChange).
    static func parseRateChange(_ text: String, decimal: String = Money.decimalMark()) throws -> Int64 {
        let typed = rateInput(text, decimal: decimal)
        guard typed.range(of: #"^[0-9]+(\.[0-9]{1,3})?$"#, options: .regularExpression) != nil else {
            throw AppError(String(localized: "Enter a rate with up to three decimals."))
        }
        let pieces = typed.split(separator: ".", omittingEmptySubsequences: false)
        let fraction = pieces.count > 1 ? String(pieces[1]).padding(toLength: 3, withPad: "0", startingAt: 0) : "000"
        guard pieces[0].count <= 7, let whole = Int64(pieces[0]), let part = Int64(fraction), whole * 1000 + part <= 1_000_000 else {
            throw AppError(String(localized: "Rate must be between 0 and 1,000%."))
        }
        return whole * 1000 + part
    }

    /// "2 years 3 months".
    static func span(_ months: Int) -> String {
        let years = months / 12, rest = months % 12
        if years != 0 && rest != 0 { return String(localized: "\(years) years \(rest) months", locale: .app) }
        if years != 0 { return String(localized: "\(years) years", locale: .app) }
        return String(localized: "\(rest) months", locale: .app)
    }

    // When the next payment falls, and which payments came without their interest, are the
    // engine's (loanSummary's quote and loanUncharged, brief 06), never worked out here.

    /// A typed planner amount: blank is 0, nil when it doesn't read.
    static func plannerAmount(_ text: String) -> Int64? {
        let trimmed = text.trimmingCharacters(in: .whitespaces)
        if trimmed.isEmpty { return 0 }
        guard let value = try? Money.parse(trimmed) else { return nil }
        return max(0, value)
    }
}

/// A dated rate change as typed; `source` keeps any fields this app doesn't edit.
struct LoanRateDraft: Identifiable, Equatable {
    var id = UUID()
    var month: String
    var rate: String
    var source: JSON?
}

/// A loan's details as typed (LoanDetails.tsx's LoanDraft).
struct LoanDraft: Equatable {
    var rate = ""
    var payment = ""
    var fees = ""
    var category = ""
    var rates: [LoanRateDraft] = []

    init() {}

    init(saved: JSON?) {
        guard let saved else { return }
        rate = Money.editable(saved.long("annualRateBasisPoints"), isRate: true)
        payment = saved.long("monthlyPayment") > 0 ? Money.editable(saved.long("monthlyPayment")) : ""
        fees = saved.long("monthlyFees") > 0 ? Money.editable(saved.long("monthlyFees")) : ""
        category = saved.text("categoryId")
        rates = saved.rows("rateHistory").map {
            LoanRateDraft(month: $0.text("month"), rate: LoanMath.rateText($0.long("annualRateMilliPercent"), decimal: Money.decimalMark()), source: $0)
        }
    }

    var isEmpty: Bool { rate.isEmpty && payment.isEmpty && fees.isEmpty && category.isEmpty && rates.isEmpty }

    /// A new rate change's month: `month`, or the first after it no other rate change has (Request
    /// 65). Only the next month was tried, so a third change could land on a month in use, which
    /// the save refuses.
    static func freeMonth(from month: String, besides rates: [LoanRateDraft]) -> String {
        let taken = Set(rates.map(\.month))
        var next = month
        while taken.contains(next) { next = Dates.addMonths(next, 1) }
        return next
    }

    /// The typed details as loan terms (loans.rs's Terms, with any fields kept from `saved`), or a
    /// sentence saying what doesn't read.
    func terms(accountId: String, saved: JSON?, requireCategory: Bool) throws -> JSON {
        guard !accountId.isEmpty else { throw AppError(String(localized: "Choose the loan account.")) }
        let typedPayment = payment.trimmingCharacters(in: .whitespaces)
        let monthly = typedPayment.isEmpty ? 0 : try Money.parse(typedPayment)
        guard monthly > 0 else { throw AppError(String(localized: "Enter the loan's monthly payment as a positive amount.")) }
        let typedFees = fees.trimmingCharacters(in: .whitespaces)
        let charges = typedFees.isEmpty ? 0 : try Money.parse(typedFees)
        guard charges >= 0 else { throw AppError(String(localized: "Enter the monthly fees as a positive amount.")) }
        let basisPoints = try LoanMath.parseRate(rate)
        let history = try rates.map { row -> JSON in
            guard Dates.isMonth(row.month) else { throw AppError(String(localized: "Choose the month each rate change starts.")) }
            var record = row.source ?? [:]
            record["month"] = .string(row.month)
            record["annualRateMilliPercent"] = .int(try LoanMath.parseRateChange(row.rate, decimal: Money.decimalMark()))
            return record
        }.sorted { $0.text("month") < $1.text("month") }
        guard Set(history.map { $0.text("month") }).count == history.count else { throw AppError(String(localized: "Keep one interest rate per month.")) }
        if requireCategory && category.isEmpty { throw AppError(String(localized: "Choose the category the payment comes from.")) }
        var record = saved ?? [:]
        record["accountId"] = .string(accountId)
        record["categoryId"] = .string(category)
        record["annualRateBasisPoints"] = .int(basisPoints)
        record["monthlyPayment"] = .int(monthly)
        record["monthlyFees"] = .int(charges)
        record["rateHistory"] = .array(history)
        return record
    }

    /// A new loan account's details for `loanSavePlan`, or nil when none were typed.
    func newTerms(accountId: String) throws -> JSON? {
        if [rate, payment, fees].allSatisfy({ $0.trimmingCharacters(in: .whitespaces).isEmpty }) { return nil }
        return Self.termsEdit(try terms(accountId: accountId, saved: nil, requireCategory: false))
    }

    /// A loan record's details as `loanSavePlan` saves them (loan_writes.rs `TermsEdit`): only
    /// these, so the rest of the saved record, its payoff plan included, stays as it is.
    static func termsEdit(_ record: JSON) -> JSON {
        ["categoryId": .string(record.text("categoryId")), "annualRateBasisPoints": .int(record.long("annualRateBasisPoints")),
         "monthlyPayment": .int(record.long("monthlyPayment")), "monthlyFees": .int(record.long("monthlyFees")),
         "rateHistory": .array(record.rows("rateHistory").map { ["month": .string($0.text("month")), "annualRateMilliPercent": .int($0.long("annualRateMilliPercent"))] })]
    }
}

// MARK: Card payments

enum PlanningCardMath {
    /// What the card payment's form opens on.
    struct Opening: Equatable {
        /// What the card owes, and what's set aside in its payment category; neither below zero.
        var owed: Int64
        var aside: Int64
        /// The amount it offers: what's set aside ("aside"), else the whole balance ("balance"),
        /// else one typed on the keypad ("other").
        var choice: String
    }

    /// The form's figures from the published ones, without reading the transactions.
    static func opening(_ budget: JSON, summary: JSON, cardId: String) -> Opening {
        let owed = max(0, -(summary.row("accounts", id: cardId)?.long("balance") ?? 0))
        let category = budget.rows("categories").first { $0.text("paymentAccountId") == cardId }?.text("id")
        let available = category.flatMap { id in summary.rows("categories").first { $0.text("id") == id } }?.long("available") ?? 0
        let aside = max(0, available)
        return Opening(owed: owed, aside: aside, choice: aside > 0 ? "aside" : owed > 0 ? "balance" : "other")
    }
}

// MARK: Payees

/// One of a payee's recent transactions, as its page lists them.
struct PayeeRecent: Identifiable {
    var id: String
    var transaction: JSON
    var date: String
    var accountId: String
    var splits: Int
    var categoryId: String
    var unassigned: Bool
    var amount: Int64
    /// Its one line's category with any subcategory ("Groceries › Produce"), as the register names it.
    var categoryPath: String? = nil
}

/// A payee's page: how many transactions, their total, and the latest of them as the register
/// orders them, from the engine's `payees` read with the payee (payee_list.rs).
struct PayeeDetail {
    var count: Int
    var total: Int64
    var recent: [PayeeRecent]

    /// `detail` is the read's `detail`; `budget` is the one it was read on, for the transactions
    /// to open and the names of the subcategories.
    init(read detail: JSON, budget: JSON) {
        count = Int(detail.long("count"))
        total = detail.long("total")
        let subcategories = SubcategoryIndex(budget: budget)
        let lines = detail.rows("recent")
        let ids = Set(lines.map { $0.text("transactionId") })
        var saved: [String: JSON] = [:]
        for t in budget["transactions"].array where ids.contains(t.text("id")) { saved[t.text("id")] = t }
        recent = lines.compactMap { line in
            guard let t = saved[line.text("transactionId")] else { return nil }
            let child = line.text("subcategoryId")
            return PayeeRecent(id: t.text("id"), transaction: t, date: line.text("date"), accountId: line.text("accountId"),
                               splits: Int(line.long("lines")), categoryId: line.text("categoryId"), unassigned: line.flag("unassigned"),
                               amount: line.long("amount"), categoryPath: subcategories.get(child).map(subcategories.pathText))
        }
    }
}

/// What renaming a payee would change: transactions (with split lines), schedules and rules,
/// from the engine's payee detail.
struct PayeeUsage: Equatable {
    var transactions: Int
    var schedules: Int
    var rules: Int

    init(read usage: JSON) {
        transactions = Int(usage.long("transactions"))
        schedules = Int(usage.long("schedules"))
        rules = Int(usage.long("rules"))
    }

    /// "12 transactions, 1 schedule, 2 rules".
    var description: String {
        planningList([PayeeText.transactions(transactions), schedules > 0 ? String(localized: "\(schedules) schedules", locale: .app) : nil,
                      rules > 0 ? String(localized: "\(rules) rules", locale: .app) : nil].compactMap { $0 })
    }
}

enum PayeeText {
    /// "12 transactions", or "1,234 transactions" grouped as the number always was.
    static func transactions(_ n: Int) -> String {
        if n < 1000 { return String(localized: "\(n) transactions", locale: .app) }
        let grouped = n.formatted(.number.locale(.app))
        return String(localized: "\(grouped) transactions")
    }
}

/// Items in a sentence ("21/10/2026, 21/11/2026"), separated in the app's language. In Arabic each
/// item keeps its own direction and the list reads right to left.
func planningList(_ items: [String]) -> String {
    planningJoined(items, separator: String(localized: ", ", comment: "Between the items of a list in a sentence, as in “3 transactions, 1 rule”."))
}

/// Parts of a line ("Due 21/10/2026 · Monthly · Checking"). In Arabic each part keeps its own
/// direction (a date, a name), and the line reads right to left.
func planningJoined(_ parts: [String], separator: String) -> String {
    guard AppLanguage.isRightToLeft else { return parts.joined(separator: separator) }
    return "\u{200F}" + parts.map { "\u{2068}" + $0 + "\u{2069}" }.joined(separator: separator)
}

/// The saved payee record for a name, as the engine's payee list reads them: the first that isn't a
/// YNAB transfer payee or deleted.
func planningPayeeRecord(_ budget: JSON, name: String) -> JSON? {
    budget.rows("payees").first { p in
        p.text("name") == name && p.text("transfer_account_id").isEmpty && !p.flag("deleted") && !name.hasPrefix("Transfer : ")
    }
}

/// What the payee rules would change, as the engine's `payeeRulePreview` reads it (payee_rules.rs,
/// brief 03b): the same run that Apply makes, so the count is what Apply changes. Its key goes with
/// Apply, which the engine refuses (`STALE_PREVIEW:`) when the transactions moved on meanwhile.
enum PayeeRulePreview {
    struct Result: Equatable, Sendable {
        var count: Int
        var transactionIds: [String]
        var key: String

        /// The engine's reply.
        init(read found: JSON) {
            count = Int(found.long("count"))
            transactionIds = found["transactionIds"].array.map(\.string)
            key = found.text("previewKey")
        }
    }

    /// Running the rules again on the store's copy of the budget it shows, with `rule` saved first
    /// when given (a rule being edited); with `only`, just where a transaction's best rule is one
    /// of those ids.
    @MainActor static func read(_ store: BudgetStore, rule: JSON? = nil, only: [String]? = nil) async throws -> Result {
        var params: JSON = [:]
        if let rule { params["rule"] = rule }
        if let only { params["ruleIds"] = JSON(only) }
        return Result(read: try await store.query("payeeRulePreview", params))
    }
}

// MARK: Store

extension BudgetStore {
    /// Accounts' balances from the published figures.
    var planningBalances: [String: Int64] {
        var balances: [String: Int64] = [:]
        for row in summary?.rows("accounts") ?? [] { balances[row.text("id")] = row.long("balance") }
        return balances
    }

    /// One account's balance from the published figures, for a form that asks for its own
    /// account's many times as it's drawn: it doesn't make the table of them all.
    func planningBalance(_ accountId: String) -> Int64? {
        summary?["accounts"].array.first { $0.text("id") == accountId }?.long("balance")
    }
}

/// A category's name as the planning screens show it, Unassigned included.
func planningCategoryName(_ budget: JSON?, _ id: String) -> String? {
    switch id {
    case "": return nil
    case Unassigned: return String(localized: "Unassigned")
    default: return budget?.row("categories", id: id)?.text("name") ?? String(localized: "Deleted category")
    }
}

/// A label over a value, in a row that leads to a picker (as TransactionEditor's rows read).
struct PlanningPickerRow: View {
    var icon: String
    var label: String
    var value: String?
    var placeholder: String
    var attention = false
    /// A category's path takes two ("Coffee & Cafés › Espresso bar"), as the transaction form's
    /// does, so its subcategory isn't cut away at large text or in a longer language.
    var lines = 1

    var body: some View {
        Label {
            VStack(alignment: .leading, spacing: 1) {
                if value != nil { Text(label).font(.caption).foregroundStyle(Color.secondary) }
                Text(value ?? placeholder).foregroundStyle(value != nil ? .primary : attention ? Color.urWarning : .secondary).lineLimit(lines)
            }
        } icon: {
            Image(systemName: icon).foregroundStyle(attention ? Color.urWarning : .secondary)
        }
    }
}

/// A round symbol before a row's title, tinted as Android's list icons are.
struct PlanningRowIcon: View {
    var symbol: String
    var tint: Color

    var body: some View {
        Image(systemName: symbol)
            .font(.system(size: 15, weight: .semibold))
            .foregroundStyle(tint)
            .frame(width: 34, height: 34)
            .background(tint.opacity(0.14), in: Circle())
            .accessibilityHidden(true)
    }
}
