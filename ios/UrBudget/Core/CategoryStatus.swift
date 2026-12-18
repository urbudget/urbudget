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

    /// A target in words: an amount that leads the sentence (if any) and the rest.
    struct Words: Equatable { var amount: Int64?; var words: String }

    /// `summary`: the category's row of the month's figures. A target that changes from a later
    /// month is read as that month has it (Request 59).
    init(category: JSON, summary: JSON?, month: String) {
        let s = summary ?? [:]
        let category = TargetChanges.forMonth(category, row: summary)
        let goal = category["goal"]
        let balanceTarget = goal.text("goal_type") == "TB"
        let available = s.long("available")
        let target = EffectiveTarget.amount(category: category, summary: s)
        let hasTarget = EffectiveTarget.has(category: category, summary: s)
        let snoozed = EffectiveTarget.snoozed(category: category, summary: s, month: month)
        self.snoozed = snoozed
        let commitments = max(0, -available, s.long("upcoming") - available)
        // Snoozing suppresses the target, not scheduled payments or money already overspent. An
        // undated balance asks for nothing this month: what it lacks is `eventually`.
        needed = snoozed || balanceTarget ? commitments
            : max(commitments, s.has("needed") ? s.long("needed") : hasTarget ? target - s.long("assigned") : 0)
        let creditOverspending = s.long("creditOverspending")
        credit = available < 0 && creditOverspending >= -available
        let required = s.long("targetFundingRequired")
        let funded = s.long("targetFundingFunded")
        var progress: Int?
        if hasTarget && !snoozed {
            if s.has("targetProgress") {
                progress = Int(min(100, max(0, s.long("targetProgress"))))
            } else if !s.has("availableIndicator") && required > 0 {
                // A summary from an older engine has only this month's funding.
                progress = Int(min(100, max(0, Double(funded) * 100 / Double(required))))
            }
        }
        self.progress = progress
        eventually = balanceTarget && progress != nil ? max(0, required - max(0, funded)) : 0
        if s.has("availableIndicator") { indicator = s.text("availableIndicator") }
        else if credit { indicator = "credit" }
        else if available < 0 { indicator = "cash" }
        else if commitments > 0 { indicator = "scheduled" }
        else if snoozed { indicator = "snoozed" }
        else if let progress { indicator = progress == 100 ? "met" : "progress" }
        else { indicator = "none" }
        if credit { status = "credit" }
        else if available < 0 { status = "negative" }
        else if needed > 0 { status = "underfunded" }
        else if available > 0 { status = "positive" }
        else { status = "zero" }
    }

    /// "120.00 needed by the 31st", "20.00 more needed by 1 October", "45.00 more needed this month",
    /// "2,000.00 more needed eventually", or "Funded" / "Fully spent" once the month's target is met.
    func targetWords(category: JSON, summary: JSON?, monthFirst: Bool) -> Words? {
        let s = summary ?? [:]
        let category = TargetChanges.forMonth(category, row: summary)
        let available = s.long("available")
        if status == "underfunded" {
            let due = indicator == "scheduled" ? JSON.null : s["targetDue"]
            let more = available > 0 || (s.has("targetFundingFunded") ? s.long("targetFundingFunded") : s.long("assigned")) > 0
            // A linked loan goal's date is its earliest open installment, a missed one included
            // (funding.rs): once that day has passed it's worded as overdue, not as a deadline ahead.
            let overdue = EffectiveTarget.of(s)?.flag("overdue") == true && due.isObject && !due["monthly"].bool && due.text("date") < Dates.today
            return Words(amount: needed, words: Self.neededWords(due: due, more: more, overdue: overdue, monthFirst: monthFirst))
        }
        if status == "negative" || status == "credit" { return nil }
        if eventually > 0 {
            return Words(amount: eventually, words: available > 0 ? String(localized: "more needed eventually") : String(localized: "needed eventually"))
        }
        guard EffectiveTarget.has(category: category, summary: s), !snoozed, let progress else { return nil }
        if progress < 100 { return Words(amount: nil, words: String(localized: "On track")) }
        if available > 0 { return Words(amount: nil, words: String(localized: "Funded")) }
        return s.long("activity") < 0 ? Words(amount: nil, words: String(localized: "Fully spent")) : nil
    }

    /// "needed this month", "more needed by the 31st", "needed by 1 October", "needed, overdue since
    /// 28 November": the words after the amount.
    static func neededWords(due: JSON, more: Bool, overdue: Bool = false, monthFirst: Bool) -> String {
        if overdue {
            let date = Dates.deadline(due.text("date"), monthFirst: monthFirst)
            return more ? String(localized: "more needed, overdue since \(date)") : String(localized: "needed, overdue since \(date)")
        }
        if !due.isObject {
            return more ? String(localized: "more needed this month") : String(localized: "needed this month")
        }
        if due["monthly"].bool {
            let day = Dates.ordinal(Int(due.text("date").dropFirst(8).prefix(2)) ?? 1)
            return more ? String(localized: "more needed by the \(day)") : String(localized: "needed by the \(day)")
        }
        let date = Dates.deadline(due.text("date"), monthFirst: monthFirst)
        return more ? String(localized: "more needed by \(date)") : String(localized: "needed by \(date)")
    }
}

/// A category's target as the engine works it out (crates/urbudget-core/src/funding.rs,
/// desktop/src/effectiveTarget.ts). A linked loan goal stores no amount (`target` is 0): its plan
/// says what the month costs, and it is edited in the planner. Use these instead of the stored
/// amount to decide whether there's a target, whether it's snoozed and whether it's overfunded.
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

    static func has(category: JSON, summary: JSON? = nil) -> Bool {
        TargetChanges.forMonth(category, row: summary).long("target") > 0 || linked(category: category, summary: summary)
    }

    /// What it asks for this month: the installments for a linked goal, else the stored amount.
    static func amount(category: JSON, summary: JSON?) -> Int64 {
        of(summary)?.long("amount") ?? TargetChanges.forMonth(category, row: summary).long("target")
    }

    /// A linked goal's snooze drops only its voluntary extra: an uncovered minimum stays visible.
    static func snoozed(category: JSON, summary: JSON?, month: String) -> Bool {
        if let e = of(summary) { return e.flag("snoozed") && e.long("unmetRequired") == 0 }
        let category = TargetChanges.forMonth(category, row: summary)
        return category.long("target") > 0 && category["goal"].text("goal_snoozed_at").hasPrefix(month)
    }

    /// Reduce Overfunding has something to take: a linked goal's removable surplus, else Available beyond the target.
    static func overfunded(category: JSON, summary: JSON) -> Bool {
        if let e = of(summary) { return e.long("removableSurplus") > 0 }
        let target = TargetChanges.forMonth(category, row: summary).long("target")
        return target > 0 && summary.long("available") > target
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
