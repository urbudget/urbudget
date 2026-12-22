import Foundation

/// What a category needs this month, as YNAB shows it (desktop/src/CategoryRow.tsx categoryState):
/// the status picks the Available pill's colour, the progress fills the target bar.
struct CategoryStatus: Equatable, Sendable {
    var needed: Int64
    var eventually: Int64
    var snoozed: Bool
    var credit: Bool
    /// Whole active target period, independent of this month's shortfall.
    var progress: Int?
    var indicator: String
    /// credit, negative, underfunded, positive or zero.
    var status: String
    /// The target in words, the engine's (`targetLine`); nil for overspending and for a target
    /// with nothing to say.
    var line: TargetLine?

    /// `summary`: the category's row of the month's figures, the engine's (engine.rs): Needed, what
    /// an undated balance needs eventually, the pill's state and indicator, whether the target is
    /// snoozed, its progress and its words are read from it, never worked out here.
    init(summary: JSON?) {
        let s = summary ?? [:]
        snoozed = s.flag("snoozed")
        // What the month still needs, overspending included, as the month's funding adds rows up
        // (`stillNeeded`, as on Android and the desktop): an undated balance asks for none of its own (`eventually`).
        needed = max(0, s.long("stillNeeded"))
        eventually = max(0, s.long("eventually"))
        indicator = s.text("availableIndicator", "none")
        credit = indicator == "credit"
        // Whole active target period; the engine leaves it out for an inactive or snoozed target.
        progress = s.flag("hasTarget") && !snoozed && !s["targetProgress"].isNull ? Int(min(100, max(0, s.long("targetProgress")))) : nil
        status = s.text("status", "zero")
        line = TargetLine(s["targetLine"])
    }
}

/// A row's target in words as the engine writes them, in its language (funding/row_words.rs):
/// "{amount} more needed by {date}", "On track", "{amount} more than needed". The app fills in
/// the amount and the date in its own formats.
struct TargetLine: Equatable, Sendable {
    /// needed, eventually, moreThanNeeded, onTrack, funded or fullySpent.
    var kind: String
    var text: String
    var amount: Int64?
    var date: String?

    init?(_ json: JSON) {
        guard json.isObject else { return nil }
        kind = json.text("kind")
        text = json.text("text")
        amount = json["amount"].isNull ? nil : json.long("amount")
        date = json["date"].isNull ? nil : json.text("date")
    }

    /// Whether a budget row shows it: the rows word what a target still needs, how it's on track
    /// and what it holds beyond its target, never "Funded" or "Fully spent" (the sheet does).
    var onRow: Bool { kind != "funded" && kind != "fullySpent" }

    /// What the target still needs (a setting can hide it on the rows), as against how it stands.
    var needs: Bool { kind == "needed" || kind == "eventually" || kind == "onTrack" }

    /// The sentence, with the amount in the budget's money format and the date as deadlines read.
    func words(currency: String, monthFirst: Bool) -> String {
        var out = text
        if let amount { out = out.replacingOccurrences(of: "{amount}", with: money(amount, currency)) }
        if let date { out = out.replacingOccurrences(of: "{date}", with: Dates.deadline(date, monthFirst: monthFirst)) }
        return out
    }
}

/// A category's target as the engine works it out (crates/urbudget-core/src/funding.rs,
/// desktop/src/effectiveTarget.ts). A linked loan goal stores no amount (`target` is 0): its plan
/// says what the month costs, and it is edited in the planner. Whether a month has a target and
/// whether it's snoozed are on the month's row (`hasTarget`, `snoozed`).
/// With a month's row as `summary`, a target that changes from a later month is that month's
/// version (`TargetChanges.forMonth`, Request 59).
enum EffectiveTarget {
    /// The engine's effective target for this month, if it has one (only linked loan goals do).
    static func of(_ summary: JSON?) -> JSON? {
        guard let value = summary?["effectiveTarget"], value.isObject else { return nil }
        return value
    }

    static func linked(category: JSON, summary: JSON? = nil) -> Bool {
        category["goal"].text("goal_type") == "LOAN" || of(summary) != nil
    }

    /// What it asks for this month: the installments for a linked goal, else the stored amount.
    static func amount(category: JSON, summary: JSON?) -> Int64 {
        of(summary)?.long("amount") ?? TargetChanges.forMonth(category, row: summary).long("target")
    }

    /// Whether Reduce Overfunding has anything to take: `overfundedBy` is more than nothing, so
    /// the budget's Overfunded view and a row's "more than needed" always agree (Request 69).
    static func overfunded(category: JSON, summary: JSON) -> Bool {
        overfundedBy(category: category, summary: summary) > 0
    }

    /// The engine calculates this once, including snoozes and commitments.
    static func overfundedBy(category _: JSON, summary: JSON) -> Int64 {
        max(0, summary.long("removableSurplus"))
    }

    /// A6-F74: what this month's plan is made of, in order (paid, minimums, scheduled extra,
    /// extra): with `amount` over them, they add up to it, less what an earlier month's transfer holds.
    static func planParts(_ e: JSON) -> [(key: String, amount: Int64)] {
        ["paid", "required", "scheduledExtra", "unscheduledExtra"].map { (key: $0, amount: e.long($0)) }.filter { $0.amount > 0 }
    }

    /// Earlier months' unpaid installments (minimums and still-open scheduled transfers), asked for on top of the plan.
    static func earlier(_ e: JSON) -> Int64 {
        e.long("arrears") + e.long("earlierScheduledExtra")
    }

    /// The linked loans' account IDs.
    static func loanIds(_ category: JSON) -> [String] {
        category["goal"]["loanAccountIds"].array.map(\.string)
    }
}
