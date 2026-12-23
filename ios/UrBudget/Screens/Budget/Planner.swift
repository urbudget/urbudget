import SwiftUI

// The Budget calendar and a category's plan page (Requests 72 and 73, the desktop's Planner.tsx):
// a budget's months over any period, category by category. Months up to this one are what happened;
// later ones are rolled forward by the engine from the targets. What's changed here stays a draft,
// shown in the plan, until Apply saves it all in one step with one Undo.

/// What the planner opens on: the calendar, or a category's plan.
struct PlannerRequest: Identifiable, Hashable {
    let id = UUID()
    var category: String?
    var month: String?
}

/// A page over the calendar: a category's plan, or on a phone the picked month day by day.
enum PlannerPage: Hashable {
    case category(String)
    case days
}

/// Later months of one category, marked across its row.
struct PlanSpan: Hashable {
    var category: String
    var from: String
    var through: String

    func contains(_ category: String, _ month: String) -> Bool { category == self.category && from <= month && month <= through }
}

/// The plan with edits in it, and which they were. `round` tells one draft's plans from the
/// next's: an old draft's never shows for a new one.
struct TriedPlan: Sendable {
    var edits: [PlanEdit]
    var round: UUID
    var plan: Plan
}

/// An amount being changed in the planner: what's typed, and whether the keypad is up for it.
/// Each kind of edit is `@Observable` itself too: the macro doesn't reach a subclass's own properties.
@MainActor @Observable
class PlanAmount {
    let pad: PadState
    var keypad = false
    var problem: String?

    init(_ cents: Int64?) { pad = PadState(cents) }

    /// What's typed, or nil while it isn't an amount.
    var value: Int64? { pad.text.isEmpty ? nil : pad.cents.map(abs) }

    /// − and +, to the next round figure from what's typed, or from `base` while nothing is.
    func step(up: Bool, from base: Int64) {
        pad.set(Plan.stepped(value ?? base, up: up))
        problem = nil
    }

    func pick(_ cents: Int64) {
        pad.set(cents)
        problem = nil
    }
}

/// A month's (or several months') target, being changed (the desktop's TargetEditor).
@MainActor @Observable
final class PlanMonthEdit: PlanAmount, Identifiable {
    enum Reach: Hashable { case only, on, several }

    let category: String
    let from: String
    /// The last month of several.
    var through: String
    var reach: Reach
    /// The plan as it was when this opened: what a change is weighed against.
    let before: Plan
    /// Its target can be changed in this month: a later one, of a target of its own.
    let can: Bool
    /// The target in force that month, and whether it adds up month to month.
    let base: Int64
    let addsUp: Bool
    /// A change of the target starts in this month.
    let starts: Bool
    /// The last month opened: several were, whatever the target's kind lets change in them.
    private let last: String

    init(category: JSON, from: String, through: String, before: Plan) {
        let id = category.text("id")
        let version = before.target(id, from)
        self.category = id
        self.from = from
        self.before = before
        addsUp = version?.addsUp == true
        let ordinary = TargetChanges.ordinary(category) && from > before.current
        // Months marked together change together only where the target adds up month to month; any
        // of them can be snoozed.
        let several = through > from && ordinary
        can = ordinary && (!several || addsUp)
        last = several ? through : from
        base = version?.amount ?? 0
        starts = before.change(id, startingIn: from) != nil
        self.through = several ? through : Dates.addMonths(from, 1)
        // A month where a change starts opens on that change (from it on); any other, on itself alone.
        reach = several ? .several : addsUp && !starts ? .only : .on
        super.init(can ? base : nil)
    }

    /// The months it changes, for the calendar's marks; from this one on marks this one.
    var span: PlanSpan { PlanSpan(category: category, from: from, through: reach == .several ? through : from) }
    /// The targets of the months it changes, as they were.
    var targets: [Int64] { Plan.each(from, span.through).map { before.target(category, $0)?.amount ?? 0 } }

    /// What's typed, as an edit: none while it's the target already, or isn't an amount.
    var edits: [PlanEdit] {
        guard can, let value else { return [] }
        if reach == .on { return value == base ? [] : [.target(category: category, from: from, through: nil, amount: value)] }
        return targets.allSatisfy { $0 == value } ? [] : [.target(category: category, from: from, through: span.through, amount: value)]
    }

    /// The months open, as they were.
    private var rows: [PlanRow] { Plan.each(from, reach == .several ? through : last).compactMap { before.row(category, $0) } }
    /// Any of them can still be snoozed.
    var snoozable: Bool { rows.contains { $0.snooze == false } }
    /// They're all snoozed already: there's no amount to change in months that ask for nothing.
    var asleep: Bool { !snoozable && rows.contains { $0.snooze == true } }
    /// The last of them, for when they ask again.
    var row: PlanRow? { rows.last }

    /// Amounts a tap away: the month before's, and ten percent either way.
    var choices: [(label: String, value: Int64)] {
        guard can else { return [] }
        let earlier = Dates.addMonths(from, -1)
        let previous = before.target(category, earlier)?.amount ?? 0
        var out: [(String, Int64)] = previous == base ? [] : [(String(localized: "Same as \(Dates.shortMonthLabel(earlier))"), previous)]
        out += Self.tenPercent(base)
        return out
    }

    static func tenPercent(_ base: Int64) -> [(String, Int64)] {
        base > 0 ? [(AppLanguage.leftToRight("+10%"), Plan.tenPercent(base, more: true)), (AppLanguage.leftToRight("−10%"), Plan.tenPercent(base, more: false))] : []
    }
}

/// The income expected in a month, being changed (the desktop's IncomeEditor): saved at once.
@MainActor @Observable
final class PlanIncomeEdit: PlanAmount, Identifiable {
    let month: String
    let later: Bool
    /// What's expected then now, if anything.
    let was: Int64?
    /// A change of it starts in this month.
    let starts: Bool
    /// That month alone, rather than from it on.
    var only: Bool

    init(month: String, plan: Plan) {
        self.month = month
        later = month > plan.current
        was = later ? plan.month(month)?.income : plan.expectedIncome
        let change = later ? plan.change(nil, startingIn: month) : nil
        starts = change != nil
        only = later && (change.map { $0.through != nil } ?? true)
        super.init(was)
    }
}

/// One of the plan page's three tools (the desktop's PlanTools).
@MainActor @Observable
final class PlanToolEdit: PlanAmount, Identifiable {
    enum Kind: Hashable { case change, oneOff, save }

    let kind: Kind
    let category: String
    let before: Plan
    var month: String {
        didSet {
            guard kind == .change, month != oldValue else { return }
            // A new target not touched yet follows the month: it starts from that month's.
            if value == before.target(category, oldValue)?.amount ?? 0 { pad.set(target) }
        }
    }

    init(_ kind: Kind, category: String, before: Plan) {
        self.kind = kind
        self.category = category
        self.before = before
        month = Dates.addMonths(before.current, kind == .save ? 6 : 1)
        super.init(kind == .change ? before.target(category, Dates.addMonths(before.current, 1))?.amount ?? 0 : nil)
    }

    var next: String { Dates.addMonths(before.current, 1) }
    /// The target in the month picked, as the changes already made leave it.
    var target: Int64 { before.target(category, month)?.amount ?? 0 }
    var perMonth: Int64 { kind == .save ? value.map { Plan.perMonth($0, from: next, by: month) } ?? 0 : 0 }

    var edits: [PlanEdit] {
        guard let value, value > 0, refusal == nil else { return [] }
        switch kind {
        case .change: return value == target ? [] : [.target(category: category, from: month, through: nil, amount: value)]
        case .oneOff: return [.raise(category: category, from: month, through: month, extra: value)]
        case .save: return [.raise(category: category, from: next, through: month, extra: perMonth, savesFor: value)]
        }
    }

    /// Why what's typed can't be done in the month picked.
    var refusal: String? {
        guard kind != .change, before.target(category, kind == .save ? next : month)?.addsUp != true else { return nil }
        return String(localized: "A one-off adds to a target that asks for an amount each month.")
    }
}

/// What's open for changing: under the page on a phone, beside it on a wide window or a fold.
enum PlannerPanel: Identifiable {
    case month(PlanMonthEdit)
    case income(PlanIncomeEdit)
    case tool(PlanToolEdit)

    var id: ObjectIdentifier {
        switch self {
        case .month(let edit): ObjectIdentifier(edit)
        case .income(let edit): ObjectIdentifier(edit)
        case .tool(let edit): ObjectIdentifier(edit)
        }
    }

    @MainActor var amount: PlanAmount {
        switch self {
        case .month(let edit): edit
        case .income(let edit): edit
        case .tool(let edit): edit
        }
    }
}

/// The planner while it's open: the period, the draft, what's being tried, and the plan shown.
/// It outlives every way it's laid out, so folding, turning or resizing the window loses nothing.
@MainActor @Observable
final class Planner {
    /// What a square shows.
    enum Show: String, CaseIterable, Identifiable {
        case target, available, assigned, spending, status
        var id: String { rawValue }

        var words: String {
            switch self {
            case .target: String(localized: "Target")
            case .available: String(localized: "Available")
            case .assigned: String(localized: "Assigned")
            case .spending: String(localized: "Spending")
            case .status: String(localized: "Status")
            }
        }

        var sentence: String {
            switch self {
            case .target: String(localized: "Each square shows the month's target.")
            case .available: String(localized: "Each square shows Available at the end of the month.")
            case .assigned: String(localized: "Each square shows what's assigned in the month.")
            case .spending: String(localized: "Each square shows the spending in the month.")
            case .status: String(localized: "Each square shows only how the month stands, by its colour.")
            }
        }
    }

    enum Only: String, CaseIterable, Identifiable {
        case all, targets, attention
        var id: String { rawValue }

        var words: String {
            switch self {
            case .all: String(localized: "All")
            case .targets: String(localized: "With targets")
            case .attention: String(localized: "Needs attention")
            }
        }
    }

    /// The month of today, and the first one the budget has anything in.
    let current: String
    let start: String
    var period: PlanPeriod
    /// How later months count everyday spending, for the calendar and every plan page: "targets"
    /// (as they ask) or "usual" (as recent months went).
    var spending = "targets"
    var show = Show.target
    var only = Only.all
    var folded: Set<String> = []
    var path: [PlannerPage] = [] {
        // Going back from a phone's day by day is being done with it.
        didSet { if !beside, oldValue.contains(.days), !path.contains(.days) { days = nil } }
    }
    /// The month shown day by day: beside the calendar where there's room, else a page over it.
    private(set) var days: String?
    /// There's a pane beside the page: a wide window, or a fold's far side.
    private(set) var beside = false
    /// The month picked on a plan page, lit in its chart and its months.
    var picked: String?

    private(set) var draft = PlanDraft()
    private(set) var panel: PlannerPanel?
    /// Months being marked across a row by a held finger.
    var marking: PlanSpan?
    /// What the open panel is trying in the plan, not kept yet.
    private(set) var trial: [PlanEdit] = []
    private(set) var round = UUID()

    /// The plan shown: with the draft, and what's being tried, in it.
    private(set) var plan: Plan?
    /// The saved plan, while changes show, for marking what they change.
    private(set) var original: Plan?
    /// The saved plan, whatever shows.
    private(set) var saved: Plan?
    /// The plan with the draft and nothing being tried.
    private(set) var steady: Plan?
    /// `plan` is for the very edits and budget on screen.
    private(set) var fresh = false
    /// Working it out has lasted long enough to say so.
    private(set) var slow = false
    /// Why the changes can't be made, or the plan can't be read.
    private(set) var problem: String?
    /// Raised to read again after a failure.
    var attempts = 0
    /// The saved plan whose budget Apply has just changed: until the next one, what was applied
    /// goes on showing rather than the figures from before it.
    @ObservationIgnored private var outdated: UUID?

    init(current: String, start: String, category: String? = nil, month: String? = nil) {
        self.current = current
        self.start = start
        period = PlanPeriod(.around, current: current, start: start)
        path = category.map { [.category($0)] } ?? []
        picked = month
    }

    /// The window has room beside the page, or hasn't any more: a month open day by day carries on
    /// where there's room for it.
    func lay(beside now: Bool) {
        guard now != beside else { return }
        beside = now
        if now { path.removeAll { $0 == .days } } else if days != nil, page == nil { path.append(.days) }
    }

    /// Every edit in the plan shown.
    var edits: [PlanEdit] { draft.edits + trial }
    /// Whether the draft can be applied now: the plan with it is worked out, and nothing else is in it.
    var applicable: Bool { fresh && trial.isEmpty && !draft.isEmpty && problem == nil }

    /// What the open panel asks of the plan.
    var wanted: [PlanEdit] {
        switch panel {
        case .month(let edit): edit.edits
        case .tool(let edit): edit.edits
        case .income, nil: []
        }
    }

    /// The category on screen, on its plan page.
    var page: String? {
        path.reversed().lazy.compactMap { if case .category(let id) = $0 { id } else { nil } }.first
    }

    // MARK: The reads (PlannerReads)

    func attempt(_ edits: [PlanEdit]) {
        guard edits != trial else { return }
        trial = edits
        changed()
    }

    private func changed() {
        if edits.isEmpty { round = UUID() }
    }

    /// Takes what the reads have, so a page draws again only when the plan it shows is another.
    func take(saved now: Loaded<Plan>, tried: Loaded<TriedPlan>) {
        let previewing = !edits.isEmpty
        let result = tried.value.flatMap { $0.round == round ? $0 : nil }
        if let outdated, now.value?.stamp != outdated || now.error != nil { self.outdated = nil }
        let holding = outdated != nil && !previewing
        let shown = previewing ? result?.plan ?? now.value : now.value
        if !holding, plan?.stamp != shown?.stamp { plan = shown }
        let compared = previewing && result != nil ? now.value : nil
        if original?.stamp != compared?.stamp { original = compared }
        if saved?.stamp != now.value?.stamp { saved = now.value }
        let settled = draft.isEmpty ? (holding ? plan : now.value) : result?.edits == draft.edits ? result?.plan : steady
        if steady?.stamp != settled?.stamp { steady = settled }
        let isFresh = !holding && (previewing ? tried.current && result?.edits == edits : now.current)
        if fresh != isFresh { fresh = isFresh }
        let isSlow = previewing ? tried.slow : now.slow
        if slow != isSlow { slow = isSlow }
        let why = previewing ? tried.error ?? now.error : now.error
        if problem != why { problem = why }
    }

    // MARK: Changing it

    /// Opens a category's month, or several, in the panel. The one that's open, asked for again,
    /// closes; another keeps what's typed, as moving on does on the desktop.
    func open(_ category: JSON, from: String, through: String) {
        if case .month(let edit) = panel, edit.category == category.text("id"), edit.from == from, edit.span.through == through {
            keep()
            return
        }
        keep()
        guard let before = steady ?? plan else { return }
        panel = .month(PlanMonthEdit(category: category, from: from, through: through, before: before))
    }

    func openIncome(_ month: String) {
        if case .income(let edit) = panel, edit.month == month { return cancel() }
        keep()
        guard let saved else { return }
        panel = .income(PlanIncomeEdit(month: month, plan: saved))
    }

    func open(_ kind: PlanToolEdit.Kind, category: String) {
        if case .tool(let edit) = panel, edit.kind == kind { return cancel() }
        keep()
        guard let before = steady ?? plan else { return }
        panel = .tool(PlanToolEdit(kind, category: category, before: before))
    }

    /// Closes the panel, keeping what it's trying among the changes not applied yet.
    func keep() {
        let kept = wanted
        panel = nil
        marking = nil
        trial = []
        draft.add(kept)
        changed()
    }

    /// Closes the panel, taking back what it was trying.
    func cancel() {
        panel = nil
        marking = nil
        trial = []
        changed()
    }

    func add(_ step: [PlanEdit]) {
        cancel()
        draft.add(step)
        changed()
    }

    func remove(_ change: PlanChange, category: String) {
        cancel()
        draft.remove(change, category: category)
        changed()
    }

    /// Snoozes months, or ends their snoozes, keeping what's typed in the panel.
    func snooze(_ category: String, from: String, through: String, on: Bool) {
        keep()
        draft.snooze(category, from: from, through: through, on: on,
                     saved: Set((saved?.snoozes[category] ?? []).flatMap { Plan.each($0.from, $0.through) }))
        changed()
    }

    func choose(_ treatment: String, category: String, saved: String) {
        draft.choose(treatment, category: category, saved: saved)
        changed()
    }

    func takeBack() {
        draft.takeBack()
        changed()
    }

    func discard() {
        cancel()
        draft = PlanDraft()
        changed()
    }

    /// The draft is saved: it's done with, and what it made goes on showing until the budget's
    /// plan is read again.
    func applied() {
        outdated = saved?.stamp
        draft = PlanDraft()
        changed()
    }

    // MARK: Pages

    /// A month day by day; the one that's open beside the calendar, asked for again, closes.
    func show(days month: String?) {
        keep()
        if let month, days != month || !beside {
            days = month
            if !beside, !path.contains(.days) { path.append(.days) }
        } else {
            days = nil
        }
    }

    /// Another month day by day, within the period.
    func stepDays(_ by: Int) {
        guard let plan, let days, let at = plan.months.firstIndex(where: { $0.month == days }), plan.months.indices.contains(at + by) else { return }
        self.days = plan.months[at + by].month
    }

    /// A category's plan, at the month picked on the calendar or the one being changed there.
    func open(page category: String, month: String? = nil) {
        keep()
        picked = month ?? days
        path.append(.category(category))
    }

    /// Another category's plan in this one's place.
    func turn(to category: String) {
        cancel()
        guard let at = path.lastIndex(where: { if case .category = $0 { true } else { false } }) else { return }
        path[at] = .category(category)
    }
}

/// Reads the planner's two plans, the saved one and the one with its edits in it, out of sight.
/// They're read here so a key typed draws nothing again but what shows it.
struct PlannerReads: View {
    @Environment(BudgetStore.self) private var store
    var planner: Planner
    @State private var saved = Loaded<Plan>()
    @State private var tried = Loaded<TriedPlan>()

    private struct Ask: Hashable {
        var version: DayVersion
        var from: String
        var to: String
        var spending: String
    }

    private struct TrialAsk: Hashable {
        var ask: Ask
        var edits: [PlanEdit]
        var round: UUID
    }

    /// Everything that changes what the planner shows of the two.
    private struct State_: Equatable {
        var saved: Int
        var savedCurrent: Bool
        var savedSlow: Bool
        var savedError: String?
        var tried: Int
        var triedCurrent: Bool
        var triedSlow: Bool
        var triedError: String?
        var edits: [PlanEdit]
        var round: UUID
    }

    var body: some View {
        let ask = Ask(version: DayVersion(store.version), from: planner.period.from, to: planner.period.to, spending: planner.spending)
        let trial = TrialAsk(ask: ask, edits: planner.edits, round: planner.round)
        Color.clear
            .accessibilityHidden(true)
            .onChange(of: planner.wanted, initial: true) { _, edits in planner.attempt(edits) }
            .loadPage("planner", version: ask, attempt: planner.attempts, into: $saved) {
                try await store.plan(from: ask.from, to: ask.to, spending: ask.spending)
            }
            .loadPage("planner.tried", version: trial, attempt: planner.attempts, into: $tried) {
                guard !trial.edits.isEmpty else { throw CancellationError() }
                return TriedPlan(edits: trial.edits, round: trial.round,
                                 plan: try await store.plan(from: ask.from, to: ask.to, spending: ask.spending, edits: trial.edits.map(\.json)))
            }
            .onChange(of: State_(saved: saved.stamp, savedCurrent: saved.current, savedSlow: saved.slow, savedError: saved.error, tried: tried.stamp,
                                 triedCurrent: tried.current, triedSlow: tried.slow, triedError: tried.error, edits: planner.edits, round: planner.round),
                      initial: true) { planner.take(saved: saved, tried: tried) }
    }
}
