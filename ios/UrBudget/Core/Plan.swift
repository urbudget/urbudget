import Foundation

// What the Budget calendar and a category's plan page read and change (Requests 72 and 73, the
// desktop's plan/model.ts). The engine does the work (crates/urbudget-core/src/plan.rs): a
// month-by-month plan of the budget, rolled forward from its targets. A change made here is an
// `Edit`; `budget_plan` shows the plan with the edits in it and says the steps that save them
// (plan/edits.rs), so what's previewed is what Apply saves.

/// One thing asked of the plan, as the engine's `Edit` takes it. `through` nil: from then on.
enum PlanEdit: Hashable, Sendable {
    /// The target is `amount` from `from` through `through`, and back to what it was after.
    case target(category: String, from: String, through: String?, amount: Int64)
    /// The target asks for `extra` more each month; `savesFor`, what it saves up for by `through`.
    case raise(category: String, from: String, through: String?, extra: Int64, savesFor: Int64? = nil)
    /// Takes away the change that starts in `from`, with the one that puts the target back.
    case remove(category: String, from: String)
    /// Snoozes the months from `from` through `through`, or ends their snoozes.
    case snooze(category: String, from: String, through: String, on: Bool)
    /// How the Forecast counts the target: "automatic", "everyday" or "setAside".
    case treatment(category: String, String)
    /// Expects `amount` of income in `month`, `only` then or from it on; nil takes that month's
    /// change away. Income is saved at once, so it's tried in the plan but never kept in a draft.
    case income(month: String, amount: Int64?, only: Bool)

    /// The category it changes; nil for income.
    var category: String? {
        switch self {
        case .target(let id, _, _, _), .raise(let id, _, _, _, _), .remove(let id, _), .snooze(let id, _, _, _), .treatment(let id, _): id
        case .income: nil
        }
    }

    /// The month the change starts in, for one that changes a target.
    var from: String? {
        switch self {
        case .target(_, let from, _, _), .raise(_, let from, _, _, _): from
        case .remove, .snooze, .treatment, .income: nil
        }
    }

    var json: JSON {
        func month(_ value: String?) -> JSON { value.map(JSON.string) ?? .null }
        switch self {
        case .target(let id, let from, let through, let amount):
            return ["type": "target", "categoryId": .string(id), "from": .string(from), "through": month(through), "amount": .int(amount)]
        case .raise(let id, let from, let through, let extra, let savesFor):
            return ["type": "raise", "categoryId": .string(id), "from": .string(from), "through": month(through), "extra": .int(extra),
                    "savesFor": savesFor.map(JSON.int) ?? .null]
        case .remove(let id, let from):
            return ["type": "remove", "categoryId": .string(id), "from": .string(from)]
        case .snooze(let id, let from, let through, let on):
            return ["type": "snooze", "categoryId": .string(id), "from": .string(from), "through": .string(through), "on": .bool(on)]
        case .treatment(let id, let treatment):
            return ["type": "treatment", "categoryId": .string(id), "treatment": .string(treatment)]
        case .income(let month, let amount, let only):
            return ["type": "income", "month": .string(month), "amount": amount.map(JSON.int) ?? .null, "only": .bool(only)]
        }
    }

    /// What it does, once saved: "Rent · From Jul 2027 on · $3,300.00". `name` is a category's.
    func words(_ currency: String, name: (String) -> String) -> String {
        func when(_ from: String, _ through: String?) -> String {
            guard let through else { return String(localized: "From \(Dates.shortMonthLabel(from)) on") }
            return through == from ? Plan.only(Dates.shortMonthLabel(from)) : Plan.span(from, through)
        }
        let parts: [String] = switch self {
        case .target(let id, let from, let through, let amount): [name(id), when(from, through), money(amount, currency)]
        case .raise(let id, let from, let through, let extra, _): [name(id), when(from, through), Money.plus(extra, currency: currency)]
        case .remove(let id, let from): [name(id), Dates.shortMonthLabel(from), String(localized: "Removed")]
        case .snooze(let id, let from, let through, let on): [name(id), when(from, through), on ? String(localized: "Snoozed") : String(localized: "Not snoozed any more")]
        case .treatment(let id, let treatment): [name(id), treatment == "automatic" ? String(localized: "Automatic") : forecastTreatmentName(treatment)]
        case .income: [String(localized: "Expected income saved")]
        }
        return parts.joined(separator: " · ")
    }
}

/// How a category stands in a month, by the budget's own rules (its Overspent, Underfunded,
/// Overfunded and Snoozed views), worst first: a group shows its categories' worst.
enum PlanState: Int, CaseIterable, Sendable {
    case overspent, underfunded, overfunded, funded, snoozed, none, empty

    init(row: JSON) {
        let s = CategoryStatus(summary: row)
        if s.status == "negative" || s.status == "credit" { self = .overspent }
        else if row.long("removableSurplus") > 0 { self = .overfunded }
        else if s.status == "underfunded" { self = .underfunded }
        else { self = s.snoozed ? .snoozed : row.flag("hasTarget") ? .funded : .none }
    }

    /// In the Budget page's words. A later month below zero "runs short": what the plan expects,
    /// not spending that happened.
    func words(planned: Bool) -> String {
        switch self {
        case .funded: planned ? String(localized: "Planned: funded") : String(localized: "Funded")
        case .underfunded: planned ? String(localized: "Planned: underfunded") : String(localized: "Underfunded")
        case .overspent: planned ? String(localized: "Planned: runs short") : String(localized: "Overspent")
        case .overfunded: String(localized: "Overfunded")
        case .snoozed: String(localized: "Snoozed")
        case .none: String(localized: "No target")
        case .empty: String(localized: "Not in the budget yet")
        }
    }
}

/// A category's month: the figures its square and its plan page show.
struct PlanRow: Hashable, Sendable {
    var target: Int64
    var carried: Int64
    var assigned: Int64
    var activity: Int64
    var available: Int64
    var state: PlanState
    /// What its Snooze button does: true to end its snooze, false to snooze it, nil for neither.
    var snooze: Bool?
    /// While it's snoozed, the month it asks again.
    var snoozedUntil: String?
    /// Its target is a linked loan's plan, of which only the extra payment can be snoozed.
    var loan: Bool

    init(_ json: JSON) {
        target = json.long("monthTarget")
        carried = json.long("carried")
        assigned = json.long("assigned")
        activity = json.long("activity")
        available = json.long("available")
        state = PlanState(row: json)
        snooze = Snooze.isOn(json)
        snoozedUntil = json["snoozedUntil"].isNull ? nil : json.text("snoozedUntil")
        loan = json["effectiveTarget"].isObject
    }
}

/// Money expected to go out of a category (plan.rs `Expected`).
struct PlanExpected: Hashable, Sendable {
    var category: String
    var date: String
    var amount: Int64
    /// scheduled, entered, bill, loan, everyday or purchase.
    var kind: String
    var payee: String
    /// Everyday spending counted as recent months went.
    var usual: Bool

    var words: String {
        if !payee.isEmpty { return payee }
        switch kind {
        case "scheduled": return String(localized: "Scheduled")
        case "entered": return String(localized: "Entered for a later date")
        case "bill": return String(localized: "Bill from its target")
        case "loan": return String(localized: "Loan payment")
        case "purchase": return String(localized: "What it's saving up for")
        default: return usual ? String(localized: "Everyday spending, as recent months went") : String(localized: "Everyday spending")
        }
    }
}

struct PlanMonth: Hashable, Sendable {
    var month: String
    /// After this one: rolled forward from the targets.
    var planned: Bool
    var rows: [String: PlanRow]
    var expected: [PlanExpected]
    var targets: Int64
    /// This month's Available at its end, by category, once what's expected is spent.
    var ending: [String: Int64]
    /// What came in, or a later month's expected income.
    var income: Int64?
    var expectedIncome: Int64?
    /// Unassigned: today's this month, and at a later month's end.
    var unassigned: Int64?
}

struct PlanShortfall: Hashable, Sendable {
    var category: String
    var month: String
    var amount: Int64
    /// The first month a raise can start in, and what it takes each month from it; 0 where the
    /// target doesn't add up month to month.
    var from: String
    var perMonth: Int64
}

/// An everyday category's recent full months against its target (plan.rs `Usual`).
struct PlanUsual: Hashable, Sendable {
    struct Month: Hashable, Sendable {
        var month: String
        var target: Int64
        var spent: Int64
    }
    var months: [Month]
    /// What it usually spends a month: the average of its last full months.
    var amount: Int64
    /// How many months running it has spent more than its target asked.
    var overRunning: Int

    /// What a raise to it asks for: whole units, rounded up.
    var raise: Int64 { (amount + 99) / 100 * 100 }
}

/// A version of a category's target: its amount, from a month on (nil for its first), and whether
/// it adds up month to month, so asking for more puts more aside.
struct PlanTarget: Hashable, Sendable {
    var from: String?
    var amount: Int64
    var addsUp: Bool
}

/// A change ahead as it was made (plan/edits.rs `Entry`): one from a month on, or one for some
/// months only with the change that puts the target back (`froms`, the months both start).
struct PlanChange: Equatable, Sendable {
    var from: String
    var through: String?
    var froms: [String]
    var amount: Int64
    /// The target in words, without its amount ("Set aside each month"); nil for income.
    var words: GuidePhrase?
    /// Made, changed or taken away by the edits, so not saved yet.
    var pending: Bool
    var removed: Bool
    /// The saved budget has it, so taking it away takes an edit.
    var saved: Bool

    init(_ json: JSON) {
        from = json.text("from")
        through = json["through"].isNull ? nil : json.text("through")
        froms = json["froms"].array.map(\.string)
        amount = json.long("amount")
        words = json["words"].isObject ? GuidePhrase(json["words"]) : nil
        pending = json.flag("pending")
        removed = json.flag("removed")
        saved = json.flag("saved")
    }

    /// "March 2027", "Only March 2027" or "Mar 2027 to May 2027".
    var when: String {
        guard let through else { return Dates.monthLabel(from) }
        return through == from ? Plan.only(Dates.monthLabel(from)) : Plan.span(from, through)
    }
}

/// Months of a category snoozed, a run of them that are alike (plan/edits.rs `Snoozed`).
struct PlanSnooze: Equatable, Sendable {
    var from: String
    var through: String
    /// Snoozed, or woken, by the edits, so not saved yet.
    var pending: Bool
    var removed: Bool

    init(_ json: JSON) {
        from = json.text("from")
        through = json.text("through")
        pending = json.flag("pending")
        removed = json.flag("removed")
    }

    /// "Only March 2027" or "Mar 2027 to May 2027".
    var when: String { through == from ? Plan.only(Dates.monthLabel(from)) : Plan.span(from, through) }
}

/// What the months ahead come to, as a phone says it on one screen (plan/outlook.rs): how they
/// stand, what each leaves, and only what's different from month to month.
struct PlanOutlook: Equatable, Sendable {
    enum Verdict: String, Sendable { case nothing, short, runsOut, over, noIncome, covered }

    /// One thing that's different in a month.
    struct Note: Hashable, Sendable {
        enum Kind: String, Sendable { case short, snoozed, onward, due, once, done }
        var kind: Kind
        /// Nil for the income.
        var category: String?
        var amount: Int64
        var was: Int64?
        /// The last of the months it runs over, where that's more than this one.
        var through: String?
        /// It started in an earlier month, which has told it.
        var told: Bool
        var date: String?
        var payee: String

        init?(_ json: JSON) {
            guard let kind = Kind(rawValue: json.text("kind")) else { return nil }
            self.kind = kind
            category = json["categoryId"].isNull ? nil : json.text("categoryId")
            amount = json.long("amount")
            was = json["was"].isNull ? nil : json.long("was")
            through = json["through"].isNull ? nil : json.text("through")
            told = json.flag("told")
            date = json["date"].isNull ? nil : json.text("date")
            payee = json.text("payee")
        }
    }

    struct Month: Equatable, Sendable {
        var month: String
        var verdict: Verdict
        /// What its categories are given.
        var planned: Int64
        var income: Int64?
        /// The income less what's planned.
        var left: Int64?
        var notes: [Note]
    }

    /// A category that runs short, and the bill that takes it there.
    struct Short: Hashable, Sendable {
        var category: String
        var month: String
        var amount: Int64
        /// This much more a month from `from` through `month` covers it; 0 where nothing even does.
        var from: String
        var perMonth: Int64
        var bill: Bill?
    }

    struct Bill: Hashable, Sendable {
        var date: String
        var amount: Int64
    }

    /// A month like most of the others.
    struct Usual: Equatable, Sendable {
        var planned: Int64
        var income: Int64?
        var left: Int64?
    }

    var verdict: Verdict
    /// The month the money runs out, or the first category runs short.
    var month: String?
    var shorts: [Short]
    var usual: Usual
    var months: [Month]

    init(_ json: JSON) {
        func amount(_ json: JSON, _ key: String) -> Int64? { json[key].isNull ? nil : json.long(key) }
        verdict = Verdict(rawValue: json.text("verdict")) ?? .nothing
        month = json["month"].isNull ? nil : json.text("month")
        shorts = json.rows("shorts").map {
            Short(category: $0.text("categoryId"), month: $0.text("month"), amount: $0.long("amount"), from: $0.text("from"), perMonth: $0.long("perMonth"),
                  bill: $0["bill"].isObject ? Bill(date: $0["bill"].text("date"), amount: $0["bill"].long("amount")) : nil)
        }
        usual = Usual(planned: json["usual"].long("planned"), income: amount(json["usual"], "income"), left: amount(json["usual"], "left"))
        months = json.rows("months").map {
            Month(month: $0.text("month"), verdict: Verdict(rawValue: $0.text("verdict")) ?? .nothing, planned: $0.long("planned"),
                  income: amount($0, "income"), left: amount($0, "left"), notes: $0.rows("notes").compactMap(Note.init))
        }
    }
}

/// The plan `budget_plan` answers, with the steps that save the edits it was asked with.
struct Plan: Sendable {
    /// This answer, apart from any other: what's worked out from it is worked out again for another.
    let stamp = UUID()
    var current: String
    var months: [PlanMonth]
    var expectedIncome: Int64?
    var shortfalls: [String: PlanShortfall]
    var usual: [String: PlanUsual]
    var targets: [String: [PlanTarget]]
    var steps: [JSON]
    var changes: [String: [PlanChange]]
    var snoozes: [String: [PlanSnooze]]
    var incomeChanges: [PlanChange]
    var outlook: PlanOutlook

    init(_ json: JSON) {
        outlook = PlanOutlook(json["outlook"])
        current = json.text("currentMonth")
        months = json.rows("months").map { m in
            func amount(_ key: String) -> Int64? { m[key].isNull ? nil : m.long(key) }
            return PlanMonth(
                month: m.text("month"), planned: m.flag("planned"),
                rows: Dictionary(m.rows("categories").map { ($0.text("id"), PlanRow($0)) }, uniquingKeysWith: { first, _ in first }),
                expected: m.rows("expected").map {
                    PlanExpected(category: $0.text("categoryId"), date: $0.text("date"), amount: $0.long("amount"), kind: $0.text("kind"),
                                 payee: $0.text("payee"), usual: $0.flag("usual"))
                },
                targets: m.long("targets"), ending: m["ending"].object.mapValues(\.int),
                income: amount("income"), expectedIncome: amount("expectedIncome"), unassigned: amount("unassigned"))
        }
        expectedIncome = json["expectedIncome"].isNull ? nil : json.long("expectedIncome")
        shortfalls = Dictionary(json.rows("shortfalls").map {
            ($0.text("categoryId"), PlanShortfall(category: $0.text("categoryId"), month: $0.text("month"), amount: $0.long("amount"),
                                                  from: $0.text("from"), perMonth: $0.long("perMonth")))
        }, uniquingKeysWith: { first, _ in first })
        usual = Dictionary(json.rows("usual").map { u in
            (u.text("categoryId"), PlanUsual(months: u.rows("months").map { .init(month: $0.text("month"), target: $0.long("target"), spent: $0.long("spent")) },
                                             amount: u.long("amount"), overRunning: Int(u.long("overRunning"))))
        }, uniquingKeysWith: { first, _ in first })
        targets = json["targetVersions"].object.mapValues { versions in
            versions.array.map { PlanTarget(from: $0["from"].isNull ? nil : $0.text("from"), amount: $0.long("target"), addsUp: $0.flag("addsUp")) }
        }
        steps = json["steps"].array
        changes = json["changes"].object.mapValues { $0.array.map(PlanChange.init) }
        snoozes = json["snoozes"].object.mapValues { $0.array.map(PlanSnooze.init) }
        incomeChanges = json.rows("incomeChanges").map(PlanChange.init)
    }

    func month(_ month: String) -> PlanMonth? { months.first { $0.month == month } }
    func row(_ category: String, _ month: String) -> PlanRow? { self.month(month)?.rows[category] }

    /// The version of a category's target in force in `month`.
    func target(_ category: String, _ month: String) -> PlanTarget? {
        targets[category]?.last { $0.from.map { $0 <= month } ?? true }
    }

    /// The change that starts in `month`, for a category (or, for none, expected income).
    func change(_ category: String?, startingIn month: String) -> PlanChange? {
        (category.map { changes[$0] ?? [] } ?? incomeChanges).first { !$0.removed && $0.froms.contains(month) }
    }

    /// Where a category's Available ends up at the plan's end.
    func end(_ category: String) -> (month: String, available: Int64)? {
        months.last { $0.month > current && $0.rows[category] != nil }.map { ($0.month, $0.rows[category]!.available) }
    }

    // MARK: Words and arithmetic the pages share (desktop plan/model.ts)

    /// "Only March 2027".
    static func only(_ month: String) -> String {
        String(localized: "plan.onlyMonth", defaultValue: "Only \(month)", comment: "A target or income for one month alone: Only March 2027")
    }

    /// "Mar 2027 to May 2027".
    static func span(_ from: String, _ through: String) -> String {
        String(localized: "\(Dates.shortMonthLabel(from)) to \(Dates.shortMonthLabel(through))")
    }

    /// Whether a category has a plan page worth opening: not a card's payment category (it follows
    /// the card), a linked loan's (its loan plan sets its target) or a hidden one. One with no
    /// target has one: its months, and the way to give it a target.
    static func has(_ category: JSON) -> Bool {
        category.text("paymentAccountId").isEmpty && category["goal"].text("goal_type") != "LOAN" && !category.flag("hidden")
    }

    /// Why a category's months can't be planned, or nil when they can be.
    static func refusal(_ category: JSON) -> String? {
        if !category.text("paymentAccountId").isEmpty { return String(localized: "A card's payment category follows the card, so it can't be planned here.") }
        if category["goal"].text("goal_type") == "LOAN" {
            return String(localized: "This category's target comes from its loan payment plan. Change the plan to change what it asks for.")
        }
        return TargetChanges.ordinary(category) ? nil : String(localized: "This category has no target. Give it one to plan its months.")
    }

    /// How many months from `from` through `to`.
    static func months(_ from: String, _ to: String) -> Int {
        (Dates.year(to) - Dates.year(from)) * 12 + Dates.monthNumber(to) - Dates.monthNumber(from) + 1
    }

    /// The months from `from` through `to`, each.
    static func each(_ from: String, _ to: String) -> [String] {
        to < from ? [] : (0..<months(from, to)).map { Dates.addMonths(from, $0) }
    }

    /// The first month the budget has anything in: an assignment or a transaction.
    static func start(_ budget: JSON, current: String) -> String {
        var first = current
        for assignment in budget.rows("assignments") { first = min(first, assignment.text("month")) }
        for transaction in budget.rows("transactions") { first = min(first, String(transaction.text("date").prefix(7))) }
        return Dates.isMonth(first) ? first : current
    }

    /// How far − and + move an amount: about a twentieth of it, as 1, 2 or 5 of a power of ten, and
    /// at least 10.00; onto the step's own multiples, never below zero.
    static func stepped(_ value: Int64, up: Bool) -> Int64 {
        let rough = max(1000, Double(abs(value)) / 20)
        let power = pow(10, floor(log10(rough)))
        let m = rough / power
        let step = Int64((m < 1.5 ? 1 : m < 3.5 ? 2 : m < 7.5 ? 5 : 10) * power)
        return max(0, up ? value / step * step + step : (value + step - 1) / step * step - step)
    }

    /// Ten percent more and less, to whole units: the quick amounts.
    static func tenPercent(_ base: Int64, more: Bool) -> Int64 {
        Int64((Double(base) * (more ? 1.1 : 0.9) / 100).rounded()) * 100
    }

    /// What saving up `amount` by `month` takes each month from `from`: whole units, rounded up.
    static func perMonth(_ amount: Int64, from: String, by month: String) -> Int64 {
        let months = Double(max(1, months(from, month)))
        return Int64((Double(amount) / months / 100).rounded(.up)) * 100
    }
}

/// The months a plan covers: one of the periods offered, or two months chosen.
struct PlanPeriod: Hashable, Sendable {
    enum Preset: String, CaseIterable, Sendable {
        case around, next12, thisYear, nextYear, last12

        var words: String {
            switch self {
            case .around: String(localized: "Last 3 months and the next 12")
            case .next12: String(localized: "Next 12 months")
            case .thisYear: String(localized: "This year")
            case .nextYear: String(localized: "Next year")
            case .last12: String(localized: "Last 12 months")
            }
        }
    }

    /// The engine's longest (plan.rs `MAX_MONTHS`).
    static let longest = 36

    /// Nil once its months were chosen one by one.
    var preset: Preset?
    var from: String
    var to: String

    /// `start`: the first month the budget has anything in, which the first period goes no further
    /// back than.
    init(_ preset: Preset, current: String, start: String) {
        self.preset = preset
        let year = Dates.year(current)
        switch preset {
        case .around:
            let back = Dates.addMonths(current, -3)
            (from, to) = (start > back && start <= current ? start : back, Dates.addMonths(current, 12))
        case .next12: (from, to) = (Dates.addMonths(current, 1), Dates.addMonths(current, 12))
        case .thisYear: (from, to) = (Dates.month(year: year, number: 1), Dates.month(year: year, number: 12))
        case .nextYear: (from, to) = (Dates.month(year: year + 1, number: 1), Dates.month(year: year + 1, number: 12))
        case .last12: (from, to) = (Dates.addMonths(current, -11), current)
        }
    }

    /// A period runs forwards and is up to three years: moving one end past the other, or further
    /// from it than that, brings it along.
    mutating func move(from month: String) {
        preset = nil
        from = month
        to = month > to ? month : min(to, Dates.addMonths(month, Self.longest - 1))
    }

    mutating func move(to month: String) {
        preset = nil
        to = month
        from = month < from ? month : max(from, Dates.addMonths(month, 1 - Self.longest))
    }

    var words: String { preset?.words ?? String(localized: "Months you chose") }
}

/// The changes made in the planner and not applied yet: a list of steps, each what was made
/// together, so the last one can be taken back.
struct PlanDraft: Equatable, Sendable {
    var steps: [[PlanEdit]] = []

    var edits: [PlanEdit] { steps.flatMap { $0 } }
    var isEmpty: Bool { steps.isEmpty }
    /// The categories they change, in the order they were first changed.
    var categories: [String] {
        var seen = Set<String>()
        return edits.compactMap(\.category).filter { seen.insert($0).inserted }
    }

    mutating func add(_ step: [PlanEdit]) { if !step.isEmpty { steps.append(step) } }
    mutating func takeBack() { _ = steps.popLast() }

    /// Takes a change away: the steps made here that started it go whole, and one the saved budget
    /// has gets an edit that removes it.
    mutating func remove(_ change: PlanChange, category: String) {
        steps.removeAll { step in
            step.contains { $0.category == category && $0.from.map(change.froms.contains) == true }
        }
        if change.saved { steps.append([.remove(category: category, from: change.from)]) }
    }

    /// Snoozes months, or ends their snoozes, as a step of its own. Where taking away the step that
    /// did the opposite is enough, that's all it does, rather than adding one that undoes it.
    /// `saved`: the months the saved budget has snoozed.
    mutating func snooze(_ category: String, from: String, through: String, on: Bool, saved: Set<String>) {
        let without = steps.filter { $0 != [.snooze(category: category, from: from, through: through, on: !on)] }
        if without.count < steps.count {
            var asleep = saved
            for case .snooze(category, let first, let last, let on) in without.flatMap({ $0 }) {
                if on { asleep.formUnion(Plan.each(first, last)) } else { asleep.subtract(Plan.each(first, last)) }
            }
            if Plan.each(from, through).allSatisfy({ asleep.contains($0) == on }) {
                steps = without
                return
            }
        }
        steps.append([.snooze(category: category, from: from, through: through, on: on)])
    }

    /// How the Forecast counts a category's target: the last choice alone, and none when it's what's saved.
    mutating func choose(_ treatment: String, category: String, saved: String) {
        steps = steps.map { step in
            step.filter { if case .treatment(category, _) = $0 { return false } else { return true } }
        }.filter { !$0.isEmpty }
        if treatment != saved { steps.append([.treatment(category: category, treatment)]) }
    }

    /// The choice not applied yet, if any.
    func treatment(_ category: String) -> String? {
        edits.reversed().lazy.compactMap { if case .treatment(category, let choice) = $0 { choice } else { nil } }.first
    }
}
