import Foundation

/// A category's target changing from a later month (Request 59, target-changes.md). The category's
/// own `target` and `goal` (the base) apply from its start until its first change; each change in
/// `targetChanges` applies from its `from` month until the next. The engine works out which
/// version a month has (`targetChange` on its row of the month's figures), and sends the list as it
/// reads it on the shown month's row (`targetVersions`), which the editor shows. The app never reads
/// the stored list itself.
enum TargetChanges {
    /// One version of a category's target: the base (`from` nil), or a change from a month. A
    /// plain amount each month has no goal (null).
    struct Version: Equatable {
        var from: String?
        var target: Int64
        var goal: JSON
    }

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

    /// The category's changes, in month order, as the engine reads them (target_changes.rs `changes`):
    /// the list on its row of the shown month's figures (`targetVersions`), each with its goal counted
    /// from its month. None until the figures come, and none when it has none.
    static func list(row: JSON?) -> [Version] {
        (row?["targetVersions"].array ?? []).map { Version(from: $0.text("from"), target: $0.long("target"), goal: $0["goal"]) }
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

    /// The workflow action that saves the category's own target from the editor's `form`
    /// (`TargetTiming.form`), with how the Forecast counts it when one is given: the engine builds
    /// the goal from the form (target_changes/form.rs), and removes the changes an older app left
    /// when a target is made where there was none.
    static func setTargetAction(category: String, form: JSON, treatment: String? = nil) -> JSON {
        var action: JSON = ["type": "setTarget", "categoryId": .string(category), "form": form]
        if let treatment { action["treatment"] = .string(treatment) }
        return action
    }

    /// The workflow action that adds the change the editor's `form` is for (its `from`), or replaces
    /// the one there. The engine builds its goal from the form, sets its creation month to `from`
    /// and keeps the list in order.
    static func setAction(category: String, form: JSON) -> JSON {
        ["type": "setTargetChange", "categoryId": .string(category), "form": form]
    }

    /// The workflow action that removes the change at `from`; the last one takes the key with it.
    static func removeAction(category: String, from: String) -> JSON {
        ["type": "removeTargetChange", "categoryId": .string(category), "from": .string(from)]
    }
}

/// The engine's `targetFields` read for a target editor (target_changes/form.rs `opening_read`,
/// form/editor.rs `extras`), on the open budget: the fields, amount and snooze switch the version
/// opens with, the months its Starts and a new change's From can take, the From a new change opens
/// on and why a picked From can't be used, the target in words and the changes ahead.
struct TargetFields: Equatable {
    /// A change after the month shown, for "Changes ahead".
    struct Ahead: Equatable {
        var from: String
        var amount: Int64
        var words: GuidePhrase
    }

    var timing: TargetTiming
    var amount: Int64
    var snoozed: Bool
    var startLimits: MonthLimits
    var fromLimits: MonthLimits
    var defaultFrom: String
    var fromRefusal: GuidePhrase?
    /// "Set aside", "Refill up to", "Balance target", "Loan payment target" or "Monthly funding".
    var kindWords: String
    /// The kind with how often: "Set aside every 2 weeks", "Balance target by {date}".
    var words: GuidePhrase
    var ahead: [Ahead]

    init(_ read: JSON, month: String) {
        timing = TargetTiming(fields: read["fields"], month: month)
        amount = read.long("amount")
        snoozed = read.flag("snoozed")
        let latest = read["startLimits"].text("latest")
        startLimits = MonthLimits(latest: latest.isEmpty ? nil : latest)
        fromLimits = MonthLimits(earliest: read["fromLimits"].text("earliest"), taken: Set(read["fromLimits"]["taken"].array.map(\.string)))
        defaultFrom = read.text("defaultFrom")
        fromRefusal = read["fromRefusal"].isObject ? GuidePhrase(read["fromRefusal"]) : nil
        kindWords = read.text("kindWords")
        words = GuidePhrase(read["words"])
        ahead = read.rows("ahead").map { Ahead(from: $0.text("from"), amount: $0.long("amount"), words: GuidePhrase($0["words"])) }
    }

    /// What the editor asks for: the category's own target (`from` nil), the change from `from`,
    /// or for a new change the version in effect in `month`, the month shown, to start in `from`.
    static func params(category: String, month: String, from: String?, newChange: Bool) -> JSON {
        ["categoryId": .string(category), "month": .string(month), "from": from.map(JSON.string) ?? .null, "newChange": .bool(newChange)]
    }

    /// The words of a target, as the category's sheet and the changes ahead list say them, its
    /// due date in the budget's date format.
    static func say(_ words: GuidePhrase, currency: String) -> String {
        words.plain(currency: currency, dateName: Money.date)
    }
}

extension BudgetStore {
    /// The engine's `targetFields` for `category` on the open budget (see `TargetFields`).
    func targetFields(category: String, from: String?, newChange: Bool) async throws -> TargetFields {
        let month = self.month
        return TargetFields(try await query("targetFields", TargetFields.params(category: category, month: month, from: from, newChange: newChange)),
                            month: month)
    }
}

/// The target editor's fields: a target's kind and when it falls due. The editor sends them as a
/// form (`form`), and the engine builds the goal from it over the version as stored
/// (target_changes/form.rs): what the person leaves as it opened stays as it was in the goal, a
/// weekly target's creation day and the date every second week counts from among it, and a change
/// of kind, cadence, interval, day or start month writes the timing afresh.
struct TargetTiming: Equatable {
    /// "set" or "refill" (a NEED), "TB", "TBD", or an imported "MF" or "DEBT".
    var behaviour = "set"
    /// `goal_cadence`: 0 once by a date, 1 monthly, 2 weekly, 3–12 every 2–11 months, 13 yearly,
    /// 14 every two years.
    var cadence = 1
    /// `goal_cadence_frequency`: every how many months, weeks or years.
    var interval = 1
    /// A weekly target's day, 0 Sunday to 6 Saturday.
    var weekday = 0
    /// A plain monthly target's day of the month; 0 for none, when it's due on the last day.
    var monthDay = 0
    /// The month the category's own target starts (a change starts in its own month).
    var start: String
    /// The day it's due by (once, or first), YYYY-MM-DD.
    var due: String

    /// The goal's kind: set aside and refill are both a NEED.
    var type: String { behaviour == "set" || behaviour == "refill" ? "NEED" : behaviour }
}

extension TargetTiming {
    /// The engine's fields (form.rs `Fields`).
    init(fields f: JSON, month: String) {
        behaviour = f.text("behaviour", "set")
        cadence = Int(f["cadence"].isNull ? 1 : f.long("cadence"))
        interval = Int(f["interval"].isNull ? 1 : f.long("interval"))
        weekday = Int(f.long("weekday"))
        monthDay = Int(f.long("monthDay"))
        start = f.text("start", month)
        due = f.text("due", "\(month)-28")
    }

    /// What the editor sends to save or preview `amount` (target_changes/form.rs `Form`): the
    /// fields as they are, the month shown, the change's month (`from`, nil for the category's own
    /// target), whether it's a new change, and the snooze switch (nil where the editor shows none:
    /// a snooze stays as stored). The fields as they opened aren't sent: the engine reads them from
    /// the version as stored, as this editor opens on it.
    func form(amount: Int64, month: String, from: String?, newChange: Bool = false, snoozed: Bool? = nil) -> JSON {
        var form: JSON = [
            "fields": ["behaviour": .string(behaviour), "cadence": .int(Int64(cadence)), "interval": .int(Int64(interval)),
                       "weekday": .int(Int64(weekday)), "monthDay": .int(Int64(monthDay)), "due": .string(due), "start": .string(start)],
            "amount": .int(amount), "month": .string(month), "from": from.map(JSON.string) ?? .null, "newChange": .bool(newChange),
        ]
        if let snoozed { form["snoozed"] = .bool(snoozed) }
        return form
    }

    /// Due once: a balance by a date, or a need due once by a date. Such a target can't be due
    /// before the month it starts (the engine refuses it).
    var once: Bool { type == "TBD" || type == "NEED" && cadence == 0 }

    /// The first day a target due once can be due when it starts in `start` (the category's own
    /// target's Starts, or a change's From); nil when it isn't due once (Request 65).
    static func earliestDue(startingIn start: String, once: Bool) -> String? {
        once && Dates.isMonth(start) ? "\(start)-01" : nil
    }

    /// `due` once the month it starts in is moved to `start` (Request 65): a target due once that
    /// would then be due before it starts is due in that month instead, on the same day where the
    /// month has it, as a calendar's end follows its start. Any other date stays as it is.
    static func due(_ due: String, startingIn start: String, once: Bool) -> String {
        guard once, Dates.isMonth(start), Dates.day(due) != nil, String(due.prefix(7)) < start else { return due }
        let last = Int(Dates.monthBounds(start).1.suffix(2)) ?? 28
        let day = min(Int(due.suffix(2)) ?? last, last)
        return "\(start)-\(day < 10 ? "0" : "")\(day)"
    }
}

extension BudgetStore {
    /// Saves the category's own target from the editor's `form`, and how the Forecast counts it
    /// when `treatment` is given, as one change (one Undo).
    func saveTarget(category: String, form: JSON, treatment: String? = nil) async throws {
        try await committingWorkflow(TargetChanges.setTargetAction(category: category, form: form, treatment: treatment))
    }

    /// Removes the category's own target, its changes from later months and how the Forecast
    /// counted it with it.
    func removeTarget(category: String) async throws {
        try await committingWorkflow(["type": "removeTarget", "categoryId": .string(category)])
    }

    /// Adds or replaces the change the editor's `form` is for (Request 59), as one change (one Undo).
    func saveTargetChange(category: String, form: JSON) async throws {
        try await committingWorkflow(TargetChanges.setAction(category: category, form: form))
    }

    /// Removes the change from `from`; the target before it carries on.
    func removeTargetChange(category: String, from: String) async throws {
        try await committingWorkflow(TargetChanges.removeAction(category: category, from: from))
    }
}
