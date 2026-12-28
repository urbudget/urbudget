import Foundation

/// The hidden categories' group in lists: an identifier, shown as `hiddenGroupName`.
let HiddenGroup = "Hidden categories"

/// The hidden categories' group as people see it, in the app's language.
var hiddenGroupName: String { String(localized: "Hidden categories") }

/// A group's name for display: people's own names as they are, the hidden group in the app's language.
func groupDisplayName(_ name: String) -> String { name == HiddenGroup ? hiddenGroupName : name }

/// How a category's line under its name reads.
enum Tone: Sendable { case muted, warning, negative, positive, snoozed }

/// One category as the budget list draws it: plain values, formatted once off the main thread.
struct CategoryRowModel: Identifiable, Equatable, Sendable {
    var id: String
    var name: String
    var group: String
    var hidden: Bool
    var payment: Bool
    var detail: String?
    /// The detail is what a target still needs (Settings can hide it; overspending always shows).
    var needs = false
    var tone: Tone
    var snoozed: Bool
    var progress: Int?
    var indicator = "none"
    var optionalBalance = false
    var status: String
    var assigned: Int64
    var assignedText: String
    var available: Int64
    var availableText: String
    var underfunded: Bool
    var overfunded: Bool
    var moved: Bool
    var note = ""

    func inView(_ view: String) -> Bool {
        switch view {
        case "underfunded": return underfunded
        case "overfunded": return overfunded
        case "available": return available > 0
        case "overspent": return available < 0
        case "snoozed": return snoozed
        default: return true
        }
    }
}

struct GroupModel: Identifiable, Equatable, Sendable {
    var name: String
    var rows: [CategoryRowModel]
    /// The group's Assigned and Available over all its categories, the engine's (`summary.groups`).
    var assigned: Int64 = 0
    var available: Int64 = 0
    var id: String { name }
}

struct BudgetModel: Equatable, Sendable {
    var readyToAssign: Int64
    var groups: [GroupModel]
    var uncategorized: Int64
    var uncategorizedCredit: Int64
    /// The engine's Needs-a-category set through today, or nil until it has been read.
    var needsCategory: Uncategorized.Counts?
    var shortfalls: [(month: String, amount: Int64)]
    var futureAssigned: Int64
    var futureReadyToAssign: Int64
    var monthNote: String?
    /// The longest figures each column must fit, for sizing the columns once.
    /// The longest figures its columns hold: a row's, which share their column with a marker or a
    /// pill's room, and a group's total, which has the column to itself.
    var widestAssigned: String
    var widestAvailable: String
    var widestAssignedTotal: String
    var widestAvailableTotal: String

    /// What later months already have of this money, a line in Unassigned; nil with none, and while
    /// one of them is short, which has a row of its own. More assigned than there is now isn't set
    /// aside for anything, so then it only says what's assigned.
    func laterNote(_ currency: String) -> String? {
        guard futureAssigned != 0, shortfalls.isEmpty else { return nil }
        let amount = money(futureAssigned, currency)
        return futureAssigned > 0 && futureReadyToAssign + futureAssigned >= 0 ? String(localized: "\(amount) is set aside for later months")
            : String(localized: "Assigned to future months: \(amount).")
    }

    static func == (a: BudgetModel, b: BudgetModel) -> Bool {
        a.readyToAssign == b.readyToAssign && a.groups == b.groups && a.uncategorized == b.uncategorized
            && a.needsCategory == b.needsCategory && a.monthNote == b.monthNote && a.futureAssigned == b.futureAssigned
            && a.shortfalls.map(\.month) == b.shortfalls.map(\.month) && a.shortfalls.map(\.amount) == b.shortfalls.map(\.amount)
    }
}

/// The views the budget's filter menu offers.
let budgetViews: [(id: String, label: String)] = [
    ("all", String(localized: "All")), ("underfunded", String(localized: "Underfunded")),
    ("overfunded", String(localized: "Overfunded")), ("available", String(localized: "Money available")),
    ("overspent", String(localized: "Overspent")), ("snoozed", String(localized: "Snoozed")),
]

/// The budget's groups in budget order, empty ones included (desktop's groupNames with empty).
func groupNames(_ budget: JSON) -> [String] {
    var names: [String] = []
    var seen: Set<String> = []
    for name in budget["groupOrder"].array.map(\.string) where !name.isEmpty && seen.insert(name).inserted { names.append(name) }
    for category in budget.rows("categories") where !category.flag("hidden") {
        let name = category.text("group", "Everyday")
        if seen.insert(name).inserted { names.append(name) }
    }
    return names
}

/// Groups a new spending category can go in: every group but the credit card payments one
/// (desktop's spendingGroups). A group asked for by name is kept even so.
func spendingGroupNames(_ budget: JSON, keeping asked: String? = nil) -> [String] {
    var ordinary: Set<String> = [], payment: Set<String> = []
    for category in budget.rows("categories") {
        let group = category.text("group", "Everyday")
        if category.text("paymentAccountId").isEmpty { ordinary.insert(group) } else { payment.insert(group) }
    }
    return groupNames(budget).filter { ordinary.contains($0) || !payment.contains($0) || $0 == asked }
}

/// The budget's groups in their saved order, each with its categories in order. Hidden ones come last.
func orderedGroups(_ budget: JSON, include: (JSON) -> Bool = { _ in true }) -> [(name: String, categories: [JSON])] {
    var ranks: [String: Int] = [:]
    for (index, id) in budget["categoryOrder"].array.enumerated() { ranks[id.string] = index }
    var groupRanks: [String: Int] = [:]
    for (index, name) in budget["groupOrder"].array.enumerated() { groupRanks[name.string] = index }
    let sorted = budget.rows("categories").filter(include).enumerated()
        .sorted { (ranks[$0.element.text("id")] ?? Int.max, $0.offset) < (ranks[$1.element.text("id")] ?? Int.max, $1.offset) }
        .map(\.element)
    var order: [String] = []
    var groups: [String: [JSON]] = [:]
    for category in sorted {
        let name = category.flag("hidden") ? HiddenGroup : category.text("group", "Everyday")
        if groups[name] == nil { order.append(name) }
        groups[name, default: []].append(category)
    }
    let rank = { (name: String) -> Int in name == HiddenGroup ? Int.max : groupRanks[name] ?? Int.max - 1 }
    return order.enumerated().sorted { (rank($0.element), $0.offset) < (rank($1.element), $1.offset) }
        .map { ($0.element, groups[$0.element] ?? []) }
}

/// What needs a category in the whole budget, kept for the budget as it stands. Every month's
/// list shows the same count, the engine's one set (`needsCategory`): kept, it's read once for a
/// snapshot rather than again with each month's list. An edit is another snapshot, read afresh;
/// so is the next day, when a transaction dated ahead comes due.
@MainActor enum NeedsCategoryKeep {
    /// What a count is for: the open budget, its snapshot and the day.
    struct Key: Equatable {
        var owner: String?
        var version: DayVersion
    }

    private static let name = "budget.needsCategory"

    static func key(_ store: BudgetStore) -> Key { Key(owner: store.pageOwner, version: DayVersion(store.version)) }

    /// The count kept for exactly this snapshot and day, if it has been made.
    static func counts(_ key: Key, keep pages: PageKeep? = nil) -> Uncategorized.Counts? {
        let kept = (pages ?? .shared).kept(name, scope: "", owner: key.owner, as: Uncategorized.Counts.self)
        return kept?.version == AnyHashable(key.version) ? kept?.value : nil
    }

    static func keep(_ counts: Uncategorized.Counts, for key: Key, in pages: PageKeep? = nil) {
        (pages ?? .shared).keep(name, scope: "", version: key.version, owner: key.owner, counts)
    }

    /// The count for the budget as it stands today: kept, or read from the engine's one set
    /// (`needsCategory`, attention.rs) through the local day and kept while the budget still
    /// stands as it was read. Nil when the engine couldn't say: never counted any other way.
    static func load(_ store: BudgetStore) async -> Uncategorized.Counts? {
        let key = key(store)
        if let known = counts(key) { return known }
        guard let read = try? await store.query("needsCategory", ["asOfDate": .string(key.version.today)]) else { return nil }
        let counts = Uncategorized.Counts(read: read)
        if key == Self.key(store) { keep(counts, for: key) }
        return counts
    }
}

/// Builds the list's model off the main thread, once per budget snapshot and month.
/// `needsCategory`: what needs a category in the whole budget, the engine's set read for this
/// snapshot (`NeedsCategoryKeep`), or nil when it hasn't been: the list never counts it itself.
func buildBudgetModel(budget: JSON, summary: JSON, month: String, needsCategory: Uncategorized.Counts? = nil) -> BudgetModel {
    let currency = budget.text("currency")
    let monthFirst = budget.text("dateFormat") == "mdy"
    var totals: [String: JSON] = [:]
    for row in summary.rows("categories") { totals[row.text("id")] = row }
    var ranks: [String: Int] = [:]
    for (index, id) in budget["categoryOrder"].array.enumerated() { ranks[id.string] = index }
    let categories = budget.rows("categories").enumerated()
        .sorted { (ranks[$0.element.text("id")] ?? Int.max, $0.offset) < (ranks[$1.element.text("id")] ?? Int.max, $1.offset) }
        .map(\.element)
    let rows: [CategoryRowModel] = categories.map { category in
        let id = category.text("id")
        let total = totals[id]
        let state = CategoryStatus(summary: total)
        let available = total?.long("available") ?? 0
        let assigned = total?.long("assigned") ?? 0
        // The engine's words, in the order the desktop's row says them: what's still needed, an
        // undated balance's rest, what it holds beyond its target (snoozed or not), how it's on track.
        let line = state.line.flatMap { $0.onRow ? $0 : nil }
        // What Reduce overfunding would take, by the Overfunded view's own rule (Request 69).
        let surplus = total.map { EffectiveTarget.overfundedBy(category: category, summary: $0) } ?? 0
        let detail: String?
        if state.status == "credit" { detail = String(localized: "Overspent on a card") }
        else if state.status == "negative" { detail = String(localized: "Overspent") }
        else if let line { detail = line.words(currency: currency, monthFirst: monthFirst) }
        else if state.snoozed { detail = String(localized: "Snoozed") }
        else { detail = nil }
        let tone: Tone
        if state.status == "negative" || state.status == "credit" { tone = .negative }
        else if state.status == "underfunded" { tone = .warning }
        else if line?.kind == "onTrack" { tone = .positive }
        else if state.snoozed && line == nil { tone = .snoozed }
        else { tone = .muted }
        return CategoryRowModel(
            id: id, name: category.text("name"), group: category.text("group", "Everyday"), hidden: category.flag("hidden"),
            payment: !category.text("paymentAccountId").isEmpty, detail: detail,
            // What targets still need hides with the setting; "Snoozed", "more than needed" and overspending always show.
            needs: state.status != "credit" && state.status != "negative" && line?.needs == true, tone: tone, snoozed: state.snoozed,
            progress: state.progress, indicator: state.indicator, optionalBalance: state.eventually > 0,
            status: state.status, assigned: assigned, assignedText: money(assigned, currency),
            available: available, availableText: money(available, currency), underfunded: state.status == "underfunded",
            overfunded: surplus > 0,
            // Money moved to or from another category this month gets a marker by Assigned.
            moved: total?.flag("moved") ?? false,
            note: category.text("note").trimmingCharacters(in: .whitespacesAndNewlines))
    }
    var byGroup: [String: [CategoryRowModel]] = [:]
    for row in rows where !row.hidden { byGroup[row.group, default: []].append(row) }
    // Each group's totals are the engine's, the hidden categories' last (a nameless entry).
    var groupTotals: [String: JSON] = [:]
    for group in summary.rows("groups") { groupTotals[group.flag("hidden") ? HiddenGroup : group.text("name")] = group }
    func model(_ name: String, _ rows: [CategoryRowModel]) -> GroupModel {
        GroupModel(name: name, rows: rows, assigned: groupTotals[name]?.long("assigned") ?? 0,
                   available: groupTotals[name]?.long("available") ?? 0)
    }
    var groups = groupNames(budget).map { model($0, byGroup[$0] ?? []) }
    let hidden = rows.filter(\.hidden)
    if !hidden.isEmpty { groups.append(model(HiddenGroup, hidden)) }
    func widest(_ texts: [String]) -> String { texts.max { $0.count < $1.count } ?? "" }
    let note = budget.rows("ynabMonths").first { $0.text("month").hasPrefix(month) }?.text("note")
    return BudgetModel(
        readyToAssign: summary.long("readyToAssign"), groups: groups,
        uncategorized: summary.long("uncategorized"), uncategorizedCredit: summary.long("uncategorizedCredit"),
        needsCategory: needsCategory,
        shortfalls: summary.rows("futureShortfalls").map { ($0.text("month"), $0.long("amount")) },
        futureAssigned: summary.long("futureAssigned"), futureReadyToAssign: summary.long("futureReadyToAssign"),
        monthNote: note?.isEmpty == false ? note : nil,
        widestAssigned: widest(rows.map(\.assignedText) + [money(0, currency)]),
        widestAvailable: widest(rows.map(\.availableText) + [money(summary.long("uncategorized"), currency)]),
        widestAssignedTotal: widest(groups.map { money($0.assigned, currency) }),
        widestAvailableTotal: widest(groups.map { money($0.available, currency) }))
}

/// A category's moves in a month, oldest first, named by where the money came from or went
/// (desktop/src/moves.ts). When they don't add up to Assigned, a first line makes up the difference.
struct MoveLine: Identifiable, Equatable {
    var id: String
    var at: String?
    var what: String
    var detail: String?
    var amount: Int64
}

/// The engine's `categoryMoves` for `category` in `month` (search/moves.rs): its moves in the
/// order they were made, with "Earlier changes" first when they don't add up to Assigned.
@MainActor func categoryMoves(_ store: BudgetStore, category: String, month: String) async throws -> [MoveLine] {
    let read = try await store.query("categoryMoves", ["categoryId": .string(category), "month": .string(month)])
    return moveLines(read, budget: store.budget ?? [:])
}

/// The read's lines, named: only the names come from the budget.
func moveLines(_ read: JSON, budget: JSON) -> [MoveLine] {
    var names: [String: String] = [:]
    for c in budget.rows("categories") { names[c.text("id")] = c.text("name") }
    var lines: [MoveLine] = read.rows("moves").map { move in
        let amount = move.long("amount")
        let other = move.text("otherCategoryId")
        let what: String
        switch move.text("kind") {
        case "quickAssign": what = quickAssignMove(move.text("detail"))
        case "merge": what = mergedMove(move.text("detail"))
        case "move" where !other.isEmpty: what = movedMove(names[other], from: amount > 0)
        case "move", "assign": what = amount > 0 ? String(localized: "Assigned") : String(localized: "Returned to Unassigned")
        default: what = move.text("description")
        }
        return MoveLine(id: "\(move.long("index"))", at: move.text("at"), what: what, detail: nil, amount: amount)
    }
    if !read["earlier"].isNull {
        lines.insert(MoveLine(id: "earlier", at: nil, what: String(localized: "Earlier changes"),
                              detail: String(localized: "Not itemised"), amount: read.long("earlier")), at: 0)
    }
    return lines
}

private func quickAssignMove(_ detail: String) -> String {
    detail.isEmpty ? String(localized: "Quick assign") : String(localized: "Quick assign: \(detail)")
}

private func mergedMove(_ detail: String) -> String {
    detail.isEmpty ? String(localized: "Merged from a deleted category") : String(localized: "Merged from \(detail)")
}

/// "Moved from Groceries" or "Moved to Groceries"; a category that's gone is "a deleted category".
private func movedMove(_ name: String?, from: Bool) -> String {
    guard let name else {
        return from ? String(localized: "Moved from a deleted category") : String(localized: "Moved to a deleted category")
    }
    return from ? String(localized: "Moved from \(name)") : String(localized: "Moved to \(name)")
}

/// The flag colours, with the budget's names for them.
let flagColors = ["red", "orange", "yellow", "green", "blue", "purple"]

/// A flag colour's name in the app's language ("Red"), for a flag without a name of its own.
func flagColorName(_ color: String) -> String {
    switch color {
    case "red": return String(localized: "Red")
    case "orange": return String(localized: "Orange")
    case "yellow": return String(localized: "Yellow")
    case "green": return String(localized: "Green")
    case "blue": return String(localized: "Blue")
    case "purple": return String(localized: "Purple")
    default: return color.prefix(1).uppercased() + color.dropFirst()
    }
}

func flagChoices(_ budget: JSON) -> [(id: String, name: String)] {
    flagColors.map { color in
        let named = budget["flagNames"].text(color)
        return (color, named.isEmpty ? flagColorName(color) : named)
    }
}
