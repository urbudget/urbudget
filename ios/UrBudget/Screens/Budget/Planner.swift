import SwiftUI

// The months ahead and a category's plan page (Requests 72 and 73). Months up to this one are what
// happened; later ones are rolled forward by the engine from the targets. A phone has them on one
// screen made for it (PlanAheadView.swift), where a change is saved by its own button, with Undo.
// A wide window has the desktop's grid (BudgetCalendarView.swift), any period category by category,
// where what's changed stays a draft, shown in the plan, until Apply saves it all in one step.

/// What the planner opens on: the months ahead, or a category's plan.
struct PlannerRequest: Identifiable, Hashable {
    let id = UUID()
    var category: String?
    var month: String?
}

/// A page over the months: a category's plan.
enum PlannerPage: Hashable {
    case category(String)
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

    /// What's typed, tried in the plan; it's saved on its own, never kept in a draft.
    var edits: [PlanEdit] {
        guard let value, value != was else { return [] }
        return [.income(month: month, amount: value, only: only)]
    }
}

/// One of the plan page's three tools (the desktop's PlanTools).
@MainActor @Observable
final class PlanToolEdit: PlanAmount, Identifiable {
    enum Kind: Hashable { case change, oneOff, save }

    let kind: Kind
    /// Empty while it's still to be chosen: saving up for something that began with no category.
    var category: String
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
        guard !category.isEmpty, let value, value > 0, refusal == nil else { return [] }
        switch kind {
        case .change: return value == target ? [] : [.target(category: category, from: month, through: nil, amount: value)]
        case .oneOff: return [.raise(category: category, from: month, through: month, extra: value)]
        case .save: return [.raise(category: category, from: next, through: month, extra: perMonth, savesFor: value)]
        }
    }

    /// Why what's typed can't be done in the month picked.
    var refusal: String? {
        guard kind != .change, !category.isEmpty, before.target(category, kind == .save ? next : month)?.addsUp != true else { return nil }
        return String(localized: "A one-off adds to a target that asks for an amount each month.")
    }
}

/// What's open for changing: over the page's foot on a phone, beside it on a wide window or a fold.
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
            case .status: String(localized: "Each square shows only how the month stands, by its color.")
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
    var path: [PlannerPage] = []
    /// The month shown day by day, beside the grid.
    private(set) var days: String?
    /// The month picked on a plan page, lit in its chart and its months.
    var picked: String?

    /// It's laid out for a phone: the next twelve months on one screen, each change saved at once.
    private(set) var pocket = false
    /// The month a phone is on; nil for all of them.
    var at: String?
    /// The month beside the year, on both sides of a fold, until one is picked; nil on one page.
    var beside: String?
    /// A finger is sliding along the bars: what's over the page follows it, the page only where it rests.
    private(set) var sliding = false
    /// A phone's month pages show the days, rather than the categories.
    var byDay = false
    /// A phone's month pages show the categories with no target too.
    var untargeted = false
    /// The draft is a phone's one change, to save as soon as the plan with it is worked out.
    private(set) var hasty = false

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
    /// What the reads had last.
    @ObservationIgnored private var reads: (saved: Loaded<Plan>, tried: Loaded<TriedPlan>)?
    /// The changes `steady` has in it: those made since aren't worked out yet.
    private var steadyEdits: [PlanEdit] = []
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

    /// The window became a phone's, or a wide one: a month open day by day stays open.
    func lay(pocket now: Bool) {
        guard now != pocket else { return }
        pocket = now
        if now {
            if let days { (at, byDay) = (days > current ? days : nil, true) }
            days = nil
        } else if byDay, let at {
            days = at
        }
    }

    /// The months asked for: a phone's are the next twelve.
    var asked: PlanPeriod { pocket ? PlanPeriod(.next12, current: current, start: start) : period }

    /// A phone's change is worked out and can be saved.
    var ready: Bool { hasty && applicable }

    /// Every edit in the plan shown.
    var edits: [PlanEdit] { draft.edits + trial }
    /// Whether the draft can be applied now: the plan with it is worked out, and nothing else is in it.
    var applicable: Bool { fresh && trial.isEmpty && !draft.isEmpty && steadyEdits == draft.edits && problem == nil }

    /// What the open panel asks of the plan.
    var wanted: [PlanEdit] {
        switch panel {
        case .month(let edit): edit.edits
        case .tool(let edit): edit.edits
        case .income(let edit): edit.edits
        case nil: []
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

    /// What's tried or kept is another. What's typed often has its plan worked out before it's kept, and
    /// then nothing is read again: what the reads have is taken as it is.
    private func changed() {
        if edits.isEmpty { round = UUID() }
        if let reads { take(saved: reads.saved, tried: reads.tried) }
    }

    /// Takes what the reads have, so a page draws again only when the plan it shows is another.
    func take(saved now: Loaded<Plan>, tried: Loaded<TriedPlan>) {
        reads = (now, tried)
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
        if draft.isEmpty || result?.edits == draft.edits, steadyEdits != draft.edits { steadyEdits = draft.edits }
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
            return moveOn()
        }
        moveOn()
        guard let before = steady ?? plan else { return }
        // Folded up, a phone is on the month being changed.
        if pocket, page == nil { at = from }
        panel = .month(PlanMonthEdit(category: category, from: from, through: through, before: before))
    }

    /// On to a month, from its bar or from what's different in it. What's being changed goes along, if it's
    /// a category's; anything else is done with. Beside the year, it takes the place of a category's own page.
    func go(to month: String, sliding: Bool = false, category: (String) -> JSON?) {
        let moves = at != month || page != nil
        guard moves || sliding != self.sliding else { return }
        let going: JSON? = if page == nil, case .month(let edit) = panel { category(edit.category) } else { nil }
        // All in one transaction: from a touch of UIKit's (the bars), a change made in a second one has
        // SwiftUI draw the first before the second's value is there, and the page would stay on the month before.
        withAnimation(sliding ? nil : turn(month)) {
            self.sliding = sliding
            guard moves else { return }
            if going == nil, panel != nil { cancel() }
            path = []
            at = month
            if let going { open(going, from: month, through: month) }
        }
    }

    /// To a month's page, or to the year's.
    func turn(to month: String?) { withAnimation(turn(month)) { at = month } }

    /// The page next to this one slides in; one further along just shows, as sliding there would go through every page between.
    private func turn(_ month: String?) -> Animation? {
        let months = plan?.outlook.months.map(\.month) ?? []
        let place: (String?) -> Int = { $0.flatMap(months.firstIndex).map { $0 + 1 } ?? 0 }
        return abs(place(month) - place(at ?? beside)) == 1 ? .snappy(duration: 0.3) : nil
    }

    func openIncome(_ month: String) {
        if case .income(let edit) = panel, edit.month == month { return cancel() }
        moveOn()
        guard let saved else { return }
        let edit = PlanIncomeEdit(month: month, plan: saved)
        // A phone's editor rises with the keypad already up where there's nothing typed yet to look at.
        if pocket, edit.was == nil { edit.keypad = true }
        panel = .income(edit)
    }

    func open(_ kind: PlanToolEdit.Kind, category: String) {
        if case .tool(let edit) = panel, edit.kind == kind { return cancel() }
        moveOn()
        guard let before = steady ?? plan else { return }
        let edit = PlanToolEdit(kind, category: category, before: before)
        if pocket { edit.keypad = true }
        panel = .tool(edit)
    }

    /// Closes the panel, keeping what it's trying among the changes not applied yet (income isn't
    /// one of them: it's saved on its own). On a phone, that saves it.
    func keep() {
        let kept: [PlanEdit] = if case .income = panel { [] } else { wanted }
        panel = nil
        marking = nil
        trial = []
        redraft { $0.add(kept) }
    }

    /// Goes on from what's open to something else: what's typed joins the changes not applied yet,
    /// as moving on does on the desktop. On a phone only its own button saves it.
    private func moveOn() { pocket ? cancel() : keep() }

    /// Changes the draft. A phone's first one is saved as soon as it's worked out; one made on top
    /// of a wide window's draft (the window became narrow) joins it, to be applied together.
    private func redraft(_ make: (inout PlanDraft) -> Void) {
        let first = draft.isEmpty
        make(&draft)
        if draft.isEmpty { hasty = false } else if first, pocket { hasty = true }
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
        redraft { $0.add(step) }
    }

    func remove(_ change: PlanChange, category: String) {
        cancel()
        redraft { $0.remove(change, category: category) }
    }

    /// Snoozes months, or ends their snoozes.
    func snooze(_ category: String, from: String, through: String, on: Bool) {
        moveOn()
        let asleep = Set((saved?.snoozes[category] ?? []).flatMap { Plan.each($0.from, $0.through) })
        redraft { $0.snooze(category, from: from, through: through, on: on, saved: asleep) }
    }

    func choose(_ treatment: String, category: String, saved: String) {
        redraft { $0.choose(treatment, category: category, saved: saved) }
    }

    func takeBack() { redraft { $0.takeBack() } }

    func discard() {
        cancel()
        redraft { $0 = PlanDraft() }
    }

    /// The draft is saved: it's done with, and what it made goes on showing until the budget's
    /// plan is read again.
    func applied() {
        outdated = saved?.stamp
        redraft { $0 = PlanDraft() }
    }

    /// What the panel was trying is saved on its own (income): it goes on showing the same way.
    func settled() {
        outdated = saved?.stamp
        cancel()
    }

    // MARK: Pages

    /// A month day by day beside the grid; the one that's open, asked for again, closes.
    func show(days month: String?) {
        keep()
        days = days == month ? nil : month
    }

    /// Another month day by day, within the period.
    func stepDays(_ by: Int) {
        guard let plan, let days, let at = plan.months.firstIndex(where: { $0.month == days }), plan.months.indices.contains(at + by) else { return }
        self.days = plan.months[at + by].month
    }

    /// A category's plan, at the month picked on the calendar or the one being changed there.
    func open(page category: String, month: String? = nil) {
        moveOn()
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
        let ask = Ask(version: DayVersion(store.version), from: planner.asked.from, to: planner.asked.to, spending: planner.spending)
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
