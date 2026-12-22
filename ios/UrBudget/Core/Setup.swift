import Foundation

// The setup walkthrough's answers, and what this device keeps about them (the desktop's setup.ts):
// the draft of a budget that isn't made yet, and, per budget, whether it shows the setup card and
// what was chosen on the last step. The engine builds the budget from the answers (setup.rs) and
// says what an open one still lacks (setup/open.rs); nothing here decides what a budget holds.

/// The formats a new budget starts in, settled on the first screen: the person's money is typed
/// and written in them before there's a budget to read them from.
struct SetupFormat: Equatable, Sendable {
    var currency: String
    var number: LibraryNumberFormat
    var date: String

    /// The device's own way of writing them, as a new budget's guess.
    static var local: SetupFormat {
        let currency = Locale.current.currency?.identifier ?? "SAR"
        let formats = StarterBudget.localFormats(currency: currency)
        return SetupFormat(currency: currency, number: formats.number, date: formats.date)
    }

    /// Another currency puts its symbol where that currency's goes.
    func with(currency code: String) -> SetupFormat {
        var next = self
        next.currency = code
        next.number.symbol = LibraryNumberFormat.defaultSymbol(code)
        return next
    }

    private var style: Money.Format { Money.Format(decimal: number.decimal, group: number.group, symbol: number.symbol, currency: currency) }

    /// An amount as typed, in cents; nil for a blank. Throws for one that doesn't read.
    func cents(_ text: String) throws -> Int64? {
        text.trimmingCharacters(in: .whitespaces).isEmpty ? nil : try Money.parse(text, style: style)
    }
    /// The same, with one that doesn't read counted as blank: for totals shown while typing, and for Skip setup.
    func loose(_ text: String) -> Int64 { (try? cents(text)) ?? 0 }
    /// An amount that has only a size: what's owed on a card, what a month costs, what comes in.
    /// Typed with a minus (as spending shows as money out), it means the same.
    func size(_ text: String) -> Int64 { Int64(clamping: loose(text).magnitude) }

    /// Cents as money, whatever Hide amounts says: for figures typed here, before there's a budget.
    func exact(_ cents: Int64) -> String { number.format(cents, currency: currency) }
    /// Cents as an amount field's text.
    func editable(_ cents: Int64) -> String { CurrencyText.format(cents, currency: currency, decimal: number.decimal, group: "") }
}

/// An account as typed: the balance is text until it's saved.
struct SetupAccount: Identifiable, Equatable {
    /// The types the first step offers; the account form has them all.
    static let types = ["checking", "savings", "cash", "creditCard"]

    var id = UUID()
    var name = ""
    var type = "checking"
    var balance = ""
    /// A card's balance is owed (the default) or a positive balance: either way typed as its size.
    var positive = false

    var card: Bool { type == "creditCard" }
    var named: Bool { !name.trimmingCharacters(in: .whitespaces).isEmpty }

    /// A card's balance typed (or pasted) with a minus means owed, and the minus goes.
    mutating func type(balance text: String) {
        let trimmed = text.trimmingCharacters(in: .whitespaces)
        if card, let first = trimmed.first, first == "-" || first == "−" {
            balance = String(trimmed.dropFirst()).trimmingCharacters(in: .whitespaces)
            positive = false
        } else {
            balance = text
        }
    }

    /// As the engine takes it: a card's balance is its size, with whether it's owed; others as typed.
    func answer(_ format: SetupFormat) -> JSON {
        ["name": .string(name.trimmingCharacters(in: .whitespaces)), "type": .string(type),
         "balance": .int(card ? format.size(balance) : format.loose(balance)),
         "balanceMode": .string(card ? (positive ? "positive" : "owed") : "signed")]
    }
}

/// What a category costs, as typed, for a month or for a year.
struct SetupAmount: Equatable {
    var text = ""
    var yearly = false

    /// A year's amount as its monthly target, rounded up so twelve months cover it (setup.rs).
    static func monthly(_ cents: Int64, yearly: Bool) -> Int64 { yearly ? (cents + 11) / 12 : cents }
    func monthly(_ format: SetupFormat) -> Int64 { Self.monthly(format.size(text), yearly: yearly) }
}

/// A category the walkthrough lists, with the place or id its amount is kept under.
struct SetupCategory: Identifiable, Equatable {
    /// "<group>.<category>" from 0 in a template, "+<n>" for an added one, or an open budget's category id.
    var id: String
    var name: String
    var group: String
}

/// The answers so far for a budget that isn't made yet, kept on the device as they're typed.
struct SetupDraft: Equatable {
    var step = 1
    var name: String
    var format: SetupFormat
    var accounts = [SetupAccount()]
    var template = BudgetTemplate.defaultID
    /// Template categories left out, by place (`SetupCategory.id`).
    var leftOut: Set<String> = []
    /// Names added; one taken away is blanked, so the others keep the place their amounts are kept under.
    var added: [String] = []
    var amounts: [String: SetupAmount] = [:]
    var income = ""

    init(name: String = String(localized: "My budget"), format: SetupFormat = .local) {
        self.name = name
        self.format = format
    }

    /// Another set has other categories in the same places: what was left out and typed goes with the old one.
    mutating func choose(template id: String) {
        guard id != template else { return }
        template = id
        leftOut = []
        amounts = amounts.filter { $0.key.hasPrefix("+") }
    }

    /// The categories the answers make, in order: the template's that weren't left out, then the added ones.
    func categories(_ template: BudgetTemplate?, own group: String = String(localized: "Other")) -> [SetupCategory] {
        (template?.places ?? []).filter { !leftOut.contains($0.id) } + ownCategories(group)
    }
    func ownCategories(_ group: String = String(localized: "Other")) -> [SetupCategory] {
        added.enumerated().compactMap { place, name in
            let name = name.trimmingCharacters(in: .whitespaces)
            return name.isEmpty ? nil : SetupCategory(id: "+\(place)", name: name, group: group)
        }
    }

    /// The answers a draft holds when it's left on `step`, as the engine takes them (setup::Answers).
    /// Typed accounts always count. The categories and what they cost count from the third step on:
    /// until someone has been through the second, the set on show is the app's suggestion, not their answer.
    func answers(at step: Int) -> JSON {
        var answers: JSON = [
            "name": .string(name.trimmingCharacters(in: .whitespaces)), "currency": .string(format.currency),
            "numberFormat": format.number.json, "dateFormat": .string(format.date),
            "accounts": .array(accounts.filter(\.named).map { $0.answer(format) }),
        ]
        guard step >= 3 else { return answers }
        answers["template"] = .string(template)
        answers["leftOut"] = JSON(leftOut.sorted())
        answers["added"] = JSON(added)
        answers["amounts"] = .array(Self.amounts(amounts, format).filter { $0.long("amount") > 0 })
        let income = format.size(income)
        if income > 0 { answers["expectedIncome"] = .int(income) }
        return answers
    }

    static func amounts(_ amounts: [String: SetupAmount], _ format: SetupFormat) -> [JSON] {
        amounts.sorted { $0.key < $1.key }.map { key, amount in
            ["category": .string(key), "amount": .int(format.size(amount.text)), "period": .string(amount.yearly ? "year" : "month")]
        }
    }

    // MARK: Kept on the device

    static let key = "setup.draft"

    /// The first screen's draft, if a walkthrough was started there and not finished. A field that
    /// doesn't read is left as a new draft has it.
    static func load(_ defaults: UserDefaults = .standard) -> SetupDraft? {
        guard let text = defaults.string(forKey: key), let saved = try? JSON.parse(text), saved.isObject else { return nil }
        let currency = saved.text("currency")
        guard !currency.isEmpty else { return nil }
        var draft = SetupDraft(name: saved.text("name"),
                               format: SetupFormat(currency: currency, number: LibraryNumberFormat(budget: saved),
                                                   date: LibrarySettings.dateFormats.contains(saved.text("dateFormat")) ? saved.text("dateFormat") : "iso"))
        draft.step = min(4, max(1, Int(saved.long("step"))))
        let accounts = saved.rows("accounts").map { row in
            SetupAccount(name: row.text("name"), type: SetupAccount.types.contains(row.text("type")) ? row.text("type") : "checking",
                         balance: row.text("balance"), positive: row.flag("positive"))
        }
        if !accounts.isEmpty { draft.accounts = accounts }
        if !saved.text("template").isEmpty { draft.template = saved.text("template") }
        draft.leftOut = Set(saved["leftOut"].array.map(\.string))
        draft.added = saved["added"].array.map(\.string)
        draft.amounts = saved["amounts"].object.mapValues { SetupAmount(text: $0.text("amount"), yearly: $0.flag("yearly")) }
        draft.income = saved.text("income")
        return draft
    }

    func save(_ defaults: UserDefaults = .standard) {
        let saved: JSON = [
            "step": .int(Int64(step)), "name": .string(name), "currency": .string(format.currency),
            "numberFormat": format.number.json, "dateFormat": .string(format.date),
            "accounts": .array(accounts.map { ["name": .string($0.name), "type": .string($0.type), "balance": .string($0.balance), "positive": .bool($0.positive)] }),
            "template": .string(template), "leftOut": JSON(leftOut.sorted()), "added": JSON(added),
            "amounts": .object(amounts.mapValues { ["amount": .string($0.text), "yearly": .bool($0.yearly)] }),
            "income": .string(income),
        ]
        defaults.set(saved.serialized(), forKey: Self.key)
    }

    static func clear(_ defaults: UserDefaults = .standard) { defaults.removeObject(forKey: key) }
}

/// How spending will keep arriving: typed in, from the bank's file, or from a bank connection.
enum SetupRoute: String, CaseIterable, Identifiable {
    case type, file, bank
    var id: Self { self }
}

/// A budget's setup on this device: whether its setup card shows, whether its money was given jobs
/// in the walkthrough, how its spending will keep arriving, and whether Budget still has to say
/// it's ready. Kept on the device, never in the budget. A budget gets one when the walkthrough
/// makes or opens it, or when it's opened while it isn't in use yet (`SetupStatus.takeIn`).
struct SetupMark: Equatable {
    var card = true
    var assigned = false
    var keep: SetupRoute?
    /// The walkthrough was just finished: Budget says so once, until that line is closed or used.
    var ready = false

    init(card: Bool = true, assigned: Bool = false, keep: SetupRoute? = nil, ready: Bool = false) {
        self.card = card
        self.assigned = assigned
        self.keep = keep
        self.ready = ready
    }

    static func key(_ budget: String) -> String { "setup.mark.\(budget)" }

    /// A budget's mark, or nil for one this device hasn't given one.
    static func load(_ budget: String, _ defaults: UserDefaults = .standard) -> SetupMark? {
        guard let text = defaults.string(forKey: key(budget)), let saved = try? JSON.parse(text), saved.has("card") else { return nil }
        return SetupMark(card: saved.flag("card"), assigned: saved.flag("assigned"), keep: SetupRoute(rawValue: saved.text("keep")), ready: saved.flag("ready"))
    }

    func save(_ budget: String, _ defaults: UserDefaults = .standard) {
        var saved: JSON = ["card": .bool(card), "assigned": .bool(assigned), "ready": .bool(ready)]
        if let keep { saved["keep"] = .string(keep.rawValue) }
        defaults.set(saved.serialized(), forKey: Self.key(budget))
    }
}

/// The marks as the walkthrough and the card change them, for whichever shows them to follow.
@MainActor @Observable
final class SetupMarks {
    static let shared = SetupMarks()
    /// Changes with any mark.
    private(set) var version = 0

    func mark(_ budget: String?) -> SetupMark? {
        _ = version
        return budget.flatMap { SetupMark.load($0) }
    }
    func set(_ budget: String?, _ mark: SetupMark) {
        guard let budget, SetupMark.load(budget) != mark else { return }
        mark.save(budget)
        version += 1
    }
    /// Changes a budget's mark, making one (with the card showing) if it has none.
    func update(_ budget: String?, _ change: (inout SetupMark) -> Void) {
        var mark = mark(budget) ?? SetupMark()
        change(&mark)
        set(budget, mark)
    }
}

/// What a budget still lacks, as the engine reads it (setup/open.rs `status`).
struct SetupStatus: Equatable {
    /// The walkthrough's steps it doesn't answer yet, in order, from 1.
    var left: [Int]
    /// Setup can be offered: a sample or an import was set up somewhere else.
    var offered: Bool
    /// A budget with no mark is taken into setup.
    var takeIn: Bool

    init(left: [Int], offered: Bool = true, takeIn: Bool = false) {
        self.left = left
        self.offered = offered
        self.takeIn = takeIn
    }
    init(_ reply: JSON) {
        self.init(left: reply["left"].array.map { Int($0.int) }, offered: reply.flag("offered"), takeIn: reply.flag("takeIn"))
    }

    static func params(unassigned: Int64, mark: SetupMark?) -> JSON {
        ["unassigned": .int(unassigned), "assigned": .bool(mark?.assigned == true), "kept": .bool(mark?.keep != nil)]
    }

    /// What the setup card shows: the finished walkthrough's line, the steps left, or nothing.
    enum Card: Equatable { case ready(SetupRoute), steps([Int]) }
    func card(_ mark: SetupMark?) -> Card? {
        guard offered, let mark else { return nil }
        if mark.ready, let keep = mark.keep { return .ready(keep) }
        return mark.card && !left.isEmpty ? .steps(left) : nil
    }
}

/// What the steps show of an open budget (setup/open.rs `page`).
struct SetupPage: Equatable {
    struct Account: Identifiable, Equatable {
        var id: String
        var name: String
        var type: String
        var card: Bool
        var balance: Int64
    }
    struct Category: Identifiable, Equatable {
        var id: String
        var name: String
        /// Nothing uses it yet, so it can still be left out.
        var unused: Bool
        /// It takes a plain amount a month; one with a target of another kind keeps it.
        var plain: Bool
        var target: Int64
    }
    struct Group: Identifiable, Equatable {
        var name: String
        var categories: [Category]
        var id: String { name }
    }
    var accounts: [Account]
    var groups: [Group]
    var expectedIncome: Int64

    init(_ reply: JSON) {
        accounts = reply.rows("accounts").map {
            Account(id: $0.text("id"), name: $0.text("name"), type: $0.text("type"), card: $0.flag("card"), balance: $0.long("balance"))
        }
        groups = reply.rows("groups").map { group in
            Group(name: group.text("name"), categories: group.rows("categories").map {
                Category(id: $0.text("id"), name: $0.text("name"), unused: $0.flag("unused"), plain: $0.flag("plain"), target: $0.long("target"))
            })
        }
        expectedIncome = reply.long("expectedIncome")
    }

    var categories: [Category] { groups.flatMap(\.categories) }
    /// The categories the third step asks about.
    var costed: [SetupCategory] {
        groups.flatMap { group in group.categories.filter(\.plain).map { SetupCategory(id: $0.id, name: $0.name, group: group.name) } }
    }
}

/// What giving the money its jobs would do, as the engine works it out (setup/open.rs `Plan`).
struct SetupPlan: Equatable {
    struct Row: Identifiable, Equatable {
        var id: String
        var name: String
        var amount: Int64
    }
    struct Group: Identifiable, Equatable {
        var name: String
        var amount: Int64
        var categories: [Row]
        var id: String { name }
    }
    /// Unassigned now; what's assigned in all; and what that leaves.
    var have: Int64 = 0
    var total: Int64 = 0
    var left: Int64 = 0
    /// How far the month's own categories fall short of what they cost. Cards come after them.
    var short: Int64 = 0
    /// The cards money is set aside for or owed on: how many, and the name when it's one.
    var cards = 0
    var card: String?
    var toCards: Int64 = 0
    var owed: Int64 = 0
    var cardsShort: Int64 = 0
    /// Where what's left can go, when everything is covered: the budget's Emergency fund.
    var spare: String?
    var groups: [Group] = []

    init() {}
    init(_ reply: JSON) {
        have = reply.long("have")
        total = reply.long("total")
        left = reply.long("left")
        short = reply.long("short")
        cards = Int(reply.long("cards"))
        card = reply["card"].isNull ? nil : reply.text("card")
        toCards = reply.long("toCards")
        owed = reply.long("owed")
        cardsShort = reply.long("cardsShort")
        spare = reply["spare"].isObject ? reply["spare"].text("name") : nil
        groups = reply.rows("groups").map { group in
            Group(name: group.text("name"), amount: group.long("amount"), categories: group.rows("categories").map {
                Row(id: $0.text("id"), name: $0.text("name"), amount: $0.long("amount"))
            })
        }
    }

    /// The leftover that goes to the spare category, when that was asked for and there is one.
    func spared(_ toSpare: Bool) -> Int64 { toSpare && spare != nil ? left : 0 }

    enum Tone { case good, warning, plain }
    func tone(_ toSpare: Bool) -> Tone { short > 0 ? .warning : total > 0 || spared(toSpare) > 0 || left > 0 ? .good : .plain }

    /// The month's own categories: short, covered, left over, or exactly spent.
    func month(_ toSpare: Bool, _ money: (Int64) -> String) -> SetupLine {
        let sparing = spared(toSpare) > 0
        if short > 0 { return SetupLine([money(short)]) { String(localized: "Your month costs \($0[0]) more than you have right now. The rest waits for payday; assign it when it arrives.") } }
        if cardsShort > 0 { return SetupLine { _ in String(localized: "Everything this month is covered.") } }
        if left > 0, !sparing {
            if let spare { return SetupLine([money(left)]) { String(localized: "\($0[0]) is left over. Put it in \(spare), or keep it for next month.") } }
            return SetupLine([money(left)]) { String(localized: "\($0[0]) is left over. It stays in Unassigned for next month.") }
        }
        if total > 0 || sparing { return SetupLine { _ in String(localized: "All of it has a job.") } }
        return SetupLine { _ in String(localized: "There's nothing to assign yet. Add your accounts and what a month costs, then come back to this step.") }
    }

    /// Then the cards, in a sentence of their own: all set aside, part of it, or none yet.
    func cards(_ money: (Int64) -> String) -> SetupLine? {
        if cardsShort > 0 {
            guard toCards > 0 else {
                if let card { return SetupLine([money(owed)]) { String(localized: "The \($0[0]) you owe on \(card) waits for payday.") } }
                return SetupLine([money(owed)]) { String(localized: "The \($0[0]) you owe on your cards waits for payday.") }
            }
            let figures = [money(toCards), money(owed), money(cardsShort)]
            if let card { return SetupLine(figures) { String(localized: "\($0[0]) of the \($0[1]) you owe on \(card) is set aside; the other \($0[2]) waits for payday.") } }
            return SetupLine(figures) { String(localized: "\($0[0]) of the \($0[1]) you owe on your cards is set aside; the other \($0[2]) waits for payday.") }
        }
        guard toCards > 0 else { return nil }
        return cards == 1 ? SetupLine([money(toCards)]) { String(localized: "\($0[0]) is set aside to pay your card.") }
            : SetupLine([money(toCards)]) { String(localized: "\($0[0]) is set aside to pay your cards.") }
    }
}

/// A sentence with its figures in bold: written with a stand-in for each, so one figure that reads
/// like another part of the sentence is never the one made bold.
struct SetupLine: Equatable {
    /// The words between the figures and the figures themselves, in order.
    var parts: [(text: String, figure: Bool)]

    init(_ figures: [String] = [], _ sentence: ([String]) -> String) {
        // Characters no name or amount has.
        let marks = figures.indices.map { String(UnicodeScalar(0xE000 + UInt32($0))!) }
        var parts: [(text: String, figure: Bool)] = []
        var words = ""
        for character in sentence(marks) {
            if let index = marks.firstIndex(of: String(character)) {
                if !words.isEmpty { parts.append((words, false)) }
                words = ""
                parts.append((figures[index], true))
            } else {
                words.append(character)
            }
        }
        if !words.isEmpty { parts.append((words, false)) }
        self.parts = parts
    }

    var text: String { parts.map(\.text).joined() }
    var styled: AttributedString {
        parts.reduce(into: AttributedString()) { line, part in
            var piece = AttributedString(part.text)
            if part.figure { piece.inlinePresentationIntent = .stronglyEmphasized }
            line += piece
        }
    }

    static func == (a: SetupLine, b: SetupLine) -> Bool { a.parts.map(\.text) == b.parts.map(\.text) && a.parts.map(\.figure) == b.parts.map(\.figure) }
}

/// The totals kept in view over each step's button.
enum SetupNotes {
    /// A card with money owed on it.
    struct Card: Equatable {
        var name: String
        var owed: Int64
    }

    /// What the cash accounts hold: the money to plan with. A card is owed, not had.
    static func cash(_ page: SetupPage?, _ rows: [SetupAccount], _ format: SetupFormat) -> Int64 {
        (page?.accounts ?? []).filter { !$0.card }.reduce(0) { $0 + $1.balance }
            + rows.filter { !$0.card && $0.named }.reduce(0) { $0 + format.loose($1.balance) }
    }
    /// The cards that owe something.
    static func cards(_ page: SetupPage?, _ rows: [SetupAccount], _ format: SetupFormat) -> [Card] {
        ((page?.accounts ?? []).filter { $0.card && $0.balance < 0 }.map { Card(name: $0.name, owed: -$0.balance) }
            + rows.filter { $0.card && $0.named && !$0.positive }.map { Card(name: $0.name.trimmingCharacters(in: .whitespaces), owed: format.size($0.balance)) })
            .filter { $0.owed > 0 }
    }

    /// What the accounts come to.
    static func accounts(cash: Int64, cards: [Card], _ money: (Int64) -> String) -> SetupLine {
        let owed = cards.reduce(0) { $0 + $1.owed }
        return owed > 0 ? SetupLine([money(cash), money(owed)]) { String(localized: "You have \($0[0]) to plan with, and owe \($0[1]) on cards.") }
            : SetupLine([money(cash)]) { String(localized: "You have \($0[0]) to plan with.") }
    }

    /// The month's cost beside what there is, with what cards are owed said from the start: it's paid from the same money.
    static func cost(_ cost: Int64, cash: Int64, cards: [Card], _ money: (Int64) -> String) -> SetupLine {
        let owed = cards.reduce(0) { $0 + $1.owed }
        if cards.isEmpty { return SetupLine([money(cost), money(cash)]) { String(localized: "Your month costs \($0[0]). You have \($0[1]).") } }
        let figures = [money(cost), money(owed), money(cash)]
        if cards.count == 1 { return SetupLine(figures) { String(localized: "Your month costs \($0[0]), plus \($0[1]) owed on \(cards[0].name). You have \($0[2]).") } }
        return SetupLine(figures) { String(localized: "Your month costs \($0[0]), plus \($0[1]) owed on your cards. You have \($0[2]).") }
    }

    /// Why the typed accounts can't go on, or nil when they can.
    static func accountsProblem(_ rows: [SetupAccount], existing: Int, _ format: SetupFormat) -> String? {
        do {
            for row in rows where try format.cents(row.balance) != nil && !row.named {
                return String(localized: "Give the account a name, or clear its balance.")
            }
        } catch {
            return error.localizedDescription
        }
        return existing + rows.filter(\.named).count > 0 ? nil : String(localized: "Add one account with a name to go on.")
    }

    /// Why the typed amounts can't go on, or nil.
    static func amountsProblem(_ texts: [String], _ format: SetupFormat) -> String? {
        do {
            for text in texts { _ = try format.cents(text) }
            return nil
        } catch {
            return error.localizedDescription
        }
    }
}
