import Foundation

/// A category's target changing from a later month (Request 59, target-changes.md). The category's
/// own `target` and `goal` (the base) apply from its start until its first change; each change in
/// `targetChanges` applies from its `from` month until the next. The engine works out which
/// version a month has (`targetChange` on its row of the month's figures); these read the list for
/// the target editor and say what the month row means.
enum TargetChanges {
    /// One version of a category's target: the base (`from` nil), or a change from a month. A
    /// plain amount each month has no goal (null).
    struct Version: Equatable {
        var from: String?
        var target: Int64
        var goal: JSON

        /// The version as a category's target fields, for what reads a category (`targetDescription`).
        var fields: JSON { goal.isNull ? ["target": .int(target)] : ["target": .int(target), "goal": goal] }
    }

    /// The kinds a change can be: an ordinary target's (a linked loan goal never changes this way).
    /// A goal without a kind reads as a monthly savings builder, as a category's own does.
    static let kinds: Set<String> = ["NEED", "TB", "TBD", "MF", "DEBT"]

    /// The largest amount the engine keeps (domain.rs `MAX_AMOUNT`).
    static let maxAmount: Int64 = 1_000_000_000_000

    /// The category has an ordinary target, which can change from a later month: an amount or a
    /// goal, not a linked loan goal and not a card payment category's. Otherwise its changes are
    /// left out whole, as the engine leaves them (target_changes.rs `ordinary`).
    static func ordinary(_ category: JSON) -> Bool {
        guard category.text("paymentAccountId").isEmpty, category["goal"].text("goal_type") != "LOAN" else { return false }
        return category.long("target") != 0 || !category["goal"].isNull
    }

    /// The category's own target and goal.
    static func base(_ category: JSON) -> Version {
        Version(from: nil, target: category.long("target"), goal: category["goal"])
    }

    /// The category's changes, by month, as the engine reads them (target_changes.rs `changes`).
    /// A malformed one (a month that isn't one, an amount out of range, a goal of a kind no
    /// ordinary target has, `LOAN` among them) is left out as if it weren't there; then of two for
    /// one month, the first stored is the one read. All are left out when the category's target
    /// isn't ordinary.
    static func list(_ category: JSON) -> [Version] {
        guard ordinary(category) else { return [] }
        var seen = Set<String>()
        var found: [Version] = []
        for entry in category["targetChanges"].array {
            let goal = entry["goal"]
            guard case .string(let from) = entry["from"], Dates.isMonth(from),
                  case .int(let target) = entry["target"], (0...maxAmount).contains(target),
                  goal.isNull || goal.isObject && (goal["goal_type"].isNull || kinds.contains(goal.text("goal_type"))),
                  seen.insert(from).inserted else { continue }
            found.append(Version(from: from, target: target, goal: goal))
        }
        return found.sorted { ($0.from ?? "") < ($1.from ?? "") }
    }

    /// The version in effect in the month of `row` (the category's row of that month's figures), as
    /// the engine says: its `targetChange` when it has one, else the base.
    static func inEffect(_ category: JSON, row: JSON?) -> Version {
        guard let change = row?["targetChange"], change.isObject, Dates.isMonth(change.text("from")) else { return base(category) }
        return Version(from: change.text("from"), target: change.long("target"), goal: change["goal"])
    }

    /// The category as the month of `row` has it: its target and goal those of the version in
    /// effect then. Everything that shows or works out a month's target reads it through this.
    static func forMonth(_ category: JSON, row: JSON?) -> JSON {
        guard let change = row?["targetChange"], change.isObject else { return category }
        var shown = category
        shown["target"] = change["target"]
        // A plain amount each month comes with no goal.
        if change["goal"].isNull { shown.remove("goal") } else { shown["goal"] = change["goal"] }
        return shown
    }

    /// The version in effect in `month`, worked out from the list: the latest change from that
    /// month or before, else the base.
    static func version(_ category: JSON, month: String) -> Version {
        list(category).last { ($0.from ?? "") <= month } ?? base(category)
    }

    /// The changes after `month`: the editor's "Changes ahead".
    static func ahead(_ category: JSON, after month: String) -> [Version] {
        list(category).filter { ($0.from ?? "") > month }
    }

    /// The latest month a new change can't start in: the month shown, the current month or the
    /// month the target starts, whichever is last. A change starts after it.
    static func notBefore(_ category: JSON, month: String, current: String) -> String {
        let start = String(category["goal"].text("goal_creation_month").prefix(7))
        return [month, current, Dates.isMonth(start) ? start : ""].max() ?? month
    }

    /// Where a new change starts unless another month is picked: the month after the month shown
    /// and the current month (and the target's start), skipping months that already have one.
    static func defaultFrom(_ category: JSON, month: String, current: String) -> String {
        let taken = Set(list(category).compactMap(\.from))
        var from = Dates.addMonths(notBefore(category, month: month, current: current), 1)
        while taken.contains(from) { from = Dates.addMonths(from, 1) }
        return from
    }

    /// Why a new change can't start in `from`, in plain words; nil when it can. The engine refuses
    /// the first two itself, in these words: a month not after this one, or not after the month the
    /// target starts. The app also keeps a new change after the month it's opened on, and off a
    /// month that has one already (saving there would replace that change).
    static func refusal(_ from: String, category: JSON, month: String, current: String) -> String? {
        let last = notBefore(category, month: month, current: current)
        guard Dates.isMonth(from), from > last else {
            // Said as what holds it back: this month, the target's start, or the month shown.
            if last == current { return String(localized: "A change can only start after this month.") }
            if last != month { return String(localized: "A change can only start after the month its target starts.") }
            return String(localized: "Choose a month after \(Dates.monthLabel(month)).")
        }
        if list(category).contains(where: { $0.from == from }) {
            return String(localized: "The target already changes from \(Dates.monthLabel(from)). Open that change under Changes ahead to edit it.")
        }
        return nil
    }

    /// Writes the category's own target; nil removes it, and its changes with it. A target made
    /// where there was none doesn't bring back changes an older app left when it removed one.
    static func setBase(_ category: inout JSON, goal: JSON?, amount: Int64) {
        guard let goal else {
            category.remove("goal")
            category["target"] = 0
            category.remove("targetChanges")
            return
        }
        if category["goal"].isNull && category.long("target") == 0 { category.remove("targetChanges") }
        category["goal"] = goal
        category["target"] = .int(amount)
    }

    /// The workflow action that adds the change at `from`, or replaces the one there. The engine
    /// sets its goal's creation month to `from` and keeps the list in order.
    static func setAction(category: String, from: String, target: Int64, goal: JSON) -> JSON {
        ["type": "setTargetChange", "categoryId": .string(category), "from": .string(from), "target": .int(target), "goal": goal]
    }

    /// The workflow action that removes the change at `from`; the last one takes the key with it.
    static func removeAction(category: String, from: String) -> JSON {
        ["type": "removeTargetChange", "categoryId": .string(category), "from": .string(from)]
    }
}

extension BudgetStore {
    /// Adds or replaces the change from `from` (Request 59), as one change (one Undo).
    func saveTargetChange(category: String, from: String, target: Int64, goal: JSON) async throws {
        try await committingWorkflow(TargetChanges.setAction(category: category, from: from, target: target, goal: goal))
    }

    /// Removes the change from `from`; the target before it carries on.
    func removeTargetChange(category: String, from: String) async throws {
        try await committingWorkflow(TargetChanges.removeAction(category: category, from: from))
    }
}
