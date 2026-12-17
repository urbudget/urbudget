import SwiftUI

/// Quick assign's options, grouped as the desktop groups them. `group` identifies the group (in
/// English); `quickAssignGroupName` names it.
struct QuickMode: Identifiable, Hashable {
    var id: String
    var label: String
    var group: String
    var hint: String
}

let quickAssignModes: [QuickMode] = { () -> [QuickMode] in
    var modes: [QuickMode] = []
    modes.append(QuickMode(id: "underfunded", label: String(localized: "Underfunded"), group: "Fund targets",
                           hint: String(localized: "Assign what targets still need, and move money to what's overspent.")))
    modes.append(QuickMode(id: "assignedLastMonth", label: String(localized: "Assigned last month"), group: "Repeat past months",
                           hint: String(localized: "Assign what each category got last month.")))
    modes.append(QuickMode(id: "spentLastMonth", label: String(localized: "Spent last month"), group: "Repeat past months",
                           hint: String(localized: "Assign what each category spent last month.")))
    modes.append(QuickMode(id: "averageAssigned", label: String(localized: "Average assigned"), group: "Repeat past months",
                           hint: String(localized: "Assign each category's 12-month average assignment.")))
    modes.append(QuickMode(id: "averageSpent", label: String(localized: "Average spent"), group: "Repeat past months",
                           hint: String(localized: "Assign each category's 12-month average spending.")))
    modes.append(QuickMode(id: "reduceOverfunding", label: String(localized: "Reduce overfunding"), group: "Clean up",
                           hint: String(localized: "Return what's beyond each target to Unassigned.")))
    modes.append(QuickMode(id: "resetAvailable", label: String(localized: "Reset available amounts"), group: "Clean up",
                           hint: String(localized: "Bring every Available to 0.00.")))
    modes.append(QuickMode(id: "resetAssigned", label: String(localized: "Reset assigned amounts"), group: "Clean up",
                           hint: String(localized: "Set this month's assignments to 0.00.")))
    return modes
}()

/// The groups of Quick assign options, in order.
let quickAssignGroups = ["Fund targets", "Repeat past months", "Clean up"]

/// A Quick assign group's name in the app's language.
func quickAssignGroupName(_ group: String) -> String {
    switch group {
    case "Fund targets": return String(localized: "Fund targets")
    case "Repeat past months": return String(localized: "Repeat past months")
    case "Clean up": return String(localized: "Clean up")
    default: return group
    }
}

/// Unassigned's sheet: the month in figures, how far this month's targets are funded, targets against
/// expected income, ways to give the money jobs (Quick assign with what each option would do, or one
/// category), and the month's recent changes.
struct UnassignedSheet: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var assignTo: () -> Void
    var editIncome: () -> Void
    /// What each Quick assign option would change, kept per month, so the sheet opens with them.
    @State private var outcomes = Loaded<[String: Int64]>()
    @State private var allChanges = false
    /// Cash age in days (-1 when there isn't one yet), kept per month.
    @State private var age = Loaded<Int64>()
    private var cashAge: Int64? { age.value }
    /// How Unassigned adds up, for the month shown (GuideLearn.swift).
    @State private var explanation: GuideExplanation?
    @State private var lesson: GuideLessonRequest?

    var body: some View {
        let currency = store.currency
        let month = store.month
        let summary = store.summary ?? [:]
        let budget = store.budget ?? [:]
        let rta = summary.long("readyToAssign")
        var totals: [String: JSON] = [:]
        for row in summary.rows("categories") { totals[row.text("id")] = row }
        let visible = budget.rows("categories").filter { !$0.flag("hidden") }
        let needed = visible.reduce(Int64(0)) { $0 + CategoryStatus(category: $1, summary: totals[$1.text("id")], month: month).needed }
        // As the desktop's month summary: with no targets there's no funding to call complete.
        let hasTargets = visible.contains { $0.long("target") > 0 || $0["goal"].isObject }
        let targets = visible.reduce(Int64(0)) { $0 + (totals[$1.text("id")]?.long("monthTarget") ?? 0) }
        let carried = visible.reduce(Int64(0)) { $0 + (totals[$1.text("id")]?.long("carried") ?? 0) }
        let income: Int64? = budget["expectedIncome"].isNull ? nil : budget.long("expectedIncome")
        let changes = Array(budget.rows("moneyMoves").filter { $0.text("month") == month }.reversed())
        let note = budget.rows("ynabMonths").first { $0.text("month").hasPrefix(month) }?.text("note") ?? ""
        return NavigationStack {
            AppList {
                Section {
                    VStack(spacing: 4) {
                        Text(amounts: money(rta, currency)).font(.system(size: 32, weight: .heavy)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.6)
                            .foregroundStyle(rta > 0 ? Color.urPositive : rta < 0 ? Color.urNegative : .primary)
                        Text(rta > 0 ? "Unassigned: ready for a job" : rta < 0 ? "More is assigned than you have"
                             : budget.rows("accounts").isEmpty ? "No money in yet" : "All of it is assigned")
                            .foregroundStyle(Color.secondary)
                    }
                    .frame(maxWidth: .infinity)
                    .listRowBackground(Color.clear)
                }
                Section {
                    if needed > 0 {
                        Notice(text: String(localized: "\(money(needed, currency)) still needed this month"), tone: "attention", icon: "target")
                    } else if hasTargets {
                        Notice(text: String(localized: "Every target has what it needs this month"), tone: "positive", icon: "checkmark.circle.fill")
                    }
                    Button(action: assignTo) {
                        Label(rta < 0 ? "Take money back" : "Assign to a category", systemImage: "arrow.left.arrow.right")
                            .fontWeight(.semibold).frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.borderedProminent)
                    .buttonBorderShape(.capsule)
                    .controlSize(.large)
                }
                .listRowBackground(Color.clear)
                .listRowSeparator(.hidden)
                .listRowInsets(EdgeInsets(top: 4, leading: 0, bottom: 4, trailing: 0))
                // The button above assigns, so the sum's own Assign is left out.
                if let explanation {
                    GuideExplainSection(explanation: explanation, skip: ["assign"], act: { _ in assignTo() },
                                        learn: { lesson = GuideLessonRequest(lesson: $0) })
                }
                figuresSection(summary, carried: carried, currency: currency)
                targetsSection(month, targets: targets, income: income, note: note, currency: currency)
                ForEach(quickAssignGroups, id: \.self) { group in
                    Section(groupTitle(group)) {
                        ForEach(quickAssignModes.filter { $0.group == group }) { mode in
                            QuickModeRow(mode: mode, outcome: outcomes.value?[mode.id], changes: outcomes.value?[quickAssignChanges(mode.id)], currency: currency)
                        }
                    }
                    .heldStill(outcomes.held)
                }
                if !changes.isEmpty { changesSection(changes) }
            }
            .groupedList()
            .tightTop()
            .navigationTitle(Dates.monthLabel(month))
            .inlineTitle()
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Close") { dismiss() } } }
            .navigationDestination(for: QuickMode.self) { QuickAssignPreview(mode: $0) { dismiss() } }
        }
        .sheetDetents([.large])
        .loadPage("unassigned.outcomes", scope: store.month, version: store.version, into: $outcomes) {
            try await quickAssignOutcomes(store)
        }
        .task(id: "\(store.version)|\(store.month)") {
            let next = await Guide.explain(store, ["kind": "unassigned"])
            if !Task.isCancelled, next != explanation { withAnimation(.snappy) { explanation = next } }
        }
        .sheet(item: $lesson) { GuideLesson(lesson: $0.lesson, ending: .done, amount: { money($0, store.currency) }) }
        .loadPage("unassigned.age", scope: store.month, version: store.version, into: $age) { [month = store.month] in
            // As the desktop's month summary works it out: the reports engine for this month alone.
            let report = try? await store.query("reports", ["from": .string(month), "to": .string(month), "accountIds": [], "categoryIds": []])
            return report.map { $0["ageOfMoney"].isNull ? -1 : $0.long("ageOfMoney") } ?? -1
        }
    }

    // MARK: Sections

    private func figuresSection(_ summary: JSON, carried: Int64, currency: String) -> some View {
        // The month's activity and available include spending that still needs a category.
        let activity = summary.long("activity") + summary.long("uncategorized")
        let available = summary.long("available") + summary.long("uncategorized")
        return Section {
            ValueRow(title: String(localized: "Carried over"), value: money(carried, currency))
            ValueRow(title: String(localized: "Income this month"), value: money(summary.long("income"), currency))
            ValueRow(title: String(localized: "Assigned"), value: money(summary.long("assigned"), currency))
            ValueRow(title: String(localized: "Activity"), value: money(activity, currency))
            ValueRow(title: String(localized: "Available"), value: money(available, currency), color: available < 0 ? .urNegative : .primary)
            ValueRow(title: String(localized: "Cash age"), value: cashAgeText, subtitle: String(localized: "How long money waits before you spend it"))
        }
    }

    private func targetsSection(_ month: String, targets: Int64, income: Int64?, note: String, currency: String) -> some View {
        let expected = income.map { money($0, currency) } ?? String(localized: "Add")
        let comparison = incomeComparison(income: income, targets: targets, currency: currency)
        return Section("Targets & income") {
            ValueRow(title: String(localized: "\(Dates.shortMonthLabel(month)) targets"), value: money(targets, currency))
            Button(action: editIncome) {
                ValueRow(title: String(localized: "Expected income"), value: expected, subtitle: comparison, color: income == nil ? .urAccent : .primary)
                    .foregroundStyle(Color.primary)
            }
            Button(action: editIncome) {
                HStack(alignment: .firstTextBaseline) {
                    Text("Month note").foregroundStyle(Color.primary)
                    Spacer(minLength: 16)
                    Text(note.isEmpty ? String(localized: "Add") : note).lineLimit(2).multilineTextAlignment(.trailing)
                        .foregroundStyle(note.isEmpty ? Color.urAccent : Color.secondary)
                }
            }
        }
    }

    private func changesSection(_ changes: [JSON]) -> some View {
        Section("Recent changes") {
            ForEach(Array((allChanges ? changes : Array(changes.prefix(4))).enumerated()), id: \.offset) { _, change in
                // The description has the change's figures in its words: while amounts are hidden, it's named alone.
                ValueRow(title: change.text("description").isEmpty ? String(localized: "Change")
                            : AmountPrivacy.shared.hidden ? String(localized: "Change hidden while amounts are hidden") : change.text("description"), value: "",
                         subtitle: Dates.dayAndMonth(change.text("at")))
            }
            if changes.count > 4 && !allChanges { Button("Show all \(changes.count)") { allChanges = true } }
        }
    }

    // MARK: Words

    /// Cash age in days, "—" when there's none yet.
    private var cashAgeText: String {
        guard let cashAge else { return "…" }
        return cashAge < 0 ? "—" : String(localized: "\(Int(cashAge)) days", locale: .app)
    }

    /// Expected income against this month's targets.
    private func incomeComparison(income: Int64?, targets: Int64, currency: String) -> String {
        guard let income else { return String(localized: "Compare your targets with what you expect to earn") }
        if targets > income { return String(localized: "Targets are \(money(targets - income, currency)) more than expected income") }
        return String(localized: "\(money(income - targets, currency)) left after targets")
    }

    /// The first group carries the Quick assign name, as the desktop's sheet heads it.
    private func groupTitle(_ group: String) -> String {
        let name = quickAssignGroupName(group)
        return group == "Fund targets" ? String(localized: "Quick assign · \(name)") : name
    }
}

/// What each Quick assign option would change in total (for `categories`, or every visible one),
/// worked out while a sheet is open.
/// They're shown together once all are known: one row at a time, each changing its look, the list
/// would ripple for as long as they took. Until then the last ones stay.
/// `underfundedLimit`: whether Underfunded keeps to the money there is (a group's choice; every
/// category's always does).
@MainActor func quickAssignOutcomes(_ store: BudgetStore, categories: [String]? = nil, underfundedLimit: Bool = true) async throws -> [String: Int64] {
    guard let budget = store.budget, let summary = store.summary else { throw CancellationError() }
    let month = store.month
    let before = summary.long("assigned")
    var assigned: [String: Int64] = [:]
    for row in summary.rows("categories") { assigned[row.text("id")] = row.long("assigned") }
    var found: [String: Int64] = [:]
    for mode in quickAssignModes {
        var params = quickAssignParams(budget, month: month, mode: mode.id, categories: categories,
                                       limit: mode.id == "underfunded" ? underfundedLimit : true)
        params["previewMonth"] = .string(month)
        let result = try? await store.query("workflow", params)
        try Task.checkCancellation()
        if let result {
            found[mode.id] = result["summary"].long("assigned") - before
            // How many categories it would change: an option can take from some what it gives
            // to others and leave the month's total as it was.
            found[quickAssignChanges(mode.id)] = Int64(result["summary"].rows("categories").filter { $0.long("assigned") != assigned[$0.text("id")] ?? 0 }.count)
        }
    }
    return found
}

/// Where the outcomes keep how many categories an option would change, beside its total.
func quickAssignChanges(_ mode: String) -> String { mode + ".changes" }

/// A group's Underfunded "Only use available money", remembered for this budget on this device
/// only when asked (F08). Without it a group keeps to the money there is, as it always has.
enum QuickAssignLimit {
    static func key(_ budgetKey: String) -> String { "quickAssign.onlyAvailable.\(budgetKey)" }

    static func remembered(_ budgetKey: String?, in defaults: UserDefaults = .standard) -> Bool? {
        guard let budgetKey else { return nil }
        return defaults.object(forKey: key(budgetKey)) as? Bool
    }

    /// Keeps `value` for the budget's groups, or forgets it (nil).
    static func remember(_ value: Bool?, for budgetKey: String?, in defaults: UserDefaults = .standard) {
        guard let budgetKey else { return }
        if let value { defaults.set(value, forKey: key(budgetKey)) } else { defaults.removeObject(forKey: key(budgetKey)) }
    }

    /// The selection's Underfunded figures (quick_assign.rs): what it assigns, what stays needed,
    /// Unassigned after, and what later months hold back.
    static func previewParams(month: String, categories: [String], limit: Bool) -> JSON {
        ["month": .string(month), "categories": JSON(categories), "limitToAvailable": .bool(limit), "asOfMonth": .string(Dates.currentMonth)]
    }

    /// Underfunded's action with the changes its preview showed: the engine refuses it, rather
    /// than doing something else, once the budget has changed.
    static func expecting(_ params: JSON, changes: [JSON]) -> JSON {
        var params = params
        params["action"]["expectedChanges"] = .array(changes.map { ["id": .string($0.text("id")), "after": .int($0.long("after"))] })
        return params
    }
}

/// A Quick assign option with what it would change; it opens its preview unless it changes nothing.
private struct QuickModeRow: View {
    var mode: QuickMode
    var outcome: Int64?
    /// How many categories it would change; with none it changes nothing.
    var changes: Int64?
    var currency: String

    /// It would change nothing: no category's amount, so not the total either.
    private var idle: Bool { outcome == 0 && (changes ?? 0) == 0 }

    var body: some View {
        let label = VStack(alignment: .leading, spacing: 2) {
            Text(mode.label).foregroundStyle(idle ? Color.secondary : Color.primary)
            Text(mode.hint).font(.footnote).foregroundStyle(Color.secondary)
        }
        // The figures of all the options arrive together: set plainly, not rolled digit by digit.
        let value = Text(amounts: outcomeText)
            .monospacedDigit()
            .foregroundStyle(outcome == nil || outcome == 0 ? Color.secondary : outcome! > 0 ? Color.urPositive : Color.urNegative)
        // Always a link, turned off when it would change nothing, so the row keeps its shape (and
        // its figure its place) as what it would do is worked out.
        NavigationLink(value: mode) { HStack { label; Spacer(); value } }
            .disabled(idle)
    }

    /// "+45.00", "No change", or "…" while it's worked out. An option that moves money between
    /// categories and leaves the total as it was shows that total's change, nothing.
    private var outcomeText: String {
        guard let outcome else { return "…" }
        if idle { return String(localized: "No change") }
        return Money.plus(outcome, currency: currency)
    }
}

/// Quick assign for one group's categories, from the group's menu on Budget.
struct GroupQuickAssignSheet: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var group: String
    @State private var outcomes = Loaded<[String: Int64]>()
    /// Underfunded's "Only use available money", once chosen here; else what's remembered, else on.
    @State private var chosenLimit: Bool?

    private struct GroupScope: Hashable {
        var group: String
        var month: String
        var limit: Bool
    }

    private var ids: [String] {
        (store.budget?.rows("categories") ?? []).filter { !$0.flag("hidden") && $0.text("group") == group }.map { $0.text("id") }
    }

    var body: some View {
        let ids = ids
        let limit = chosenLimit ?? QuickAssignLimit.remembered(store.budgetKey) ?? true
        NavigationStack {
            AppList {
                ForEach(quickAssignGroups, id: \.self) { section in
                    Section(quickAssignGroupName(section)) {
                        ForEach(quickAssignModes.filter { $0.group == section }) { mode in
                            QuickModeRow(mode: mode, outcome: outcomes.value?[mode.id], changes: outcomes.value?[quickAssignChanges(mode.id)], currency: store.currency)
                        }
                    }
                    .heldStill(outcomes.held)
                }
            }
            .groupedList()
            .navigationTitle("Quick assign · \(group)")
            .inlineTitle()
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Close") { dismiss() } } }
            .navigationDestination(for: QuickMode.self) {
                QuickAssignPreview(mode: $0, categories: ids, scope: group, limit: Binding(get: { limit }, set: { chosenLimit = $0 })) { dismiss() }
            }
        }
        .sheetDetents([.large])
        .loadPage("group.outcomes", scope: GroupScope(group: group, month: store.month, limit: limit), version: store.version, into: $outcomes) {
            try await quickAssignOutcomes(store, categories: ids, underfundedLimit: limit)
        }
    }
}

/// One category's change in a Quick assign preview.
private struct QuickRow: Identifiable {
    var id: String
    var name: String
    var before: Int64
    var after: Int64
    var availableAfter: Int64
}

/// A Quick assign option explained with the budget's own numbers before applying it: what it assigns
/// and returns, Unassigned before and after, each category's change, and warnings when it would
/// over-assign or leave categories overspent.
private struct QuickAssignPreview: View {
    @Environment(BudgetStore.self) private var store
    var mode: QuickMode
    /// The categories it works on (one group's) and their name, or every visible category.
    var categories: [String]? = nil
    var scope: String? = nil
    /// A group's Underfunded "Only use available money"; none for every category, always limited.
    var limit: Binding<Bool>? = nil
    var done: () -> Void
    /// What the option would do, kept per option and month, so going back to one opens on it.
    @State private var previewed = Loaded<JSON>()
    @State private var saving = false
    /// "Remember for this budget", once changed here; else on when a choice is remembered.
    @State private var remember: Bool?
    /// Why applying it failed.
    @State private var applyError: String?
    /// Hidden amounts (AmountPrivacy): the review's figures show with its own eye, as desktop's
    /// Quick assign and the category delete's review do.
    @State private var reveal = AmountReveal()
    private var preview: JSON? { previewed.value }
    private var failed: String? { applyError ?? previewed.error }

    private struct PreviewScope: Hashable {
        var mode: String
        var categories: [String]?
        var month: String
        var limit: Bool
    }

    /// The selection's choice applies: a group's Underfunded.
    private var choosing: Bool { mode.id == "underfunded" && limit != nil }
    /// Whether the option keeps to the money there is.
    private var limited: Bool { mode.id == "underfunded" ? limit?.wrappedValue ?? true : true }

    var body: some View {
        let currency = store.currency
        let month = store.month
        let summary = store.summary ?? [:]
        let visible = categories?.count ?? (store.budget?.rows("categories") ?? []).count { !$0.flag("hidden") }
        let rows = preview.map(changedRows) ?? []
        let assigns = rows.filter { $0.after > $0.before }.reduce(Int64(0)) { $0 + $1.after - $1.before }
        let returns = rows.filter { $0.after < $0.before }.reduce(Int64(0)) { $0 + $1.before - $1.after }
        let after = preview?["summary"]
        return AppList {
            Section {
                Text(explain(mode.id, month)).foregroundStyle(Color.secondary)
            } footer: {
                Text(scopeText(visible: visible, month: month))
            }
            if choosing, let limit { limitSection(limit) }
            if let failed { FormErrorView(message: failed) }
            if let after {
                figuresSection(after, summary: summary, assigns: assigns, returns: returns, changed: rows.count, visible: visible, currency: currency)
                if let funding = preview?["funding"], funding.isObject { fundingSection(funding, currency: currency) }
                if after.long("readyToAssign") < 0 {
                    Notice(text: String(localized: "This assigns more than you have: Unassigned would be \(money(after.long("readyToAssign"), currency))."),
                           tone: "negative", icon: "exclamationmark.triangle.fill")
                }
                let overspent = after.rows("categories").count { $0.long("available") < 0 }
                if overspent > 0 {
                    Notice(text: String(localized: "\(overspent) categories stay overspent.", locale: .app), tone: "attention")
                }
                if rows.isEmpty {
                    Notice(text: String(localized: "Nothing to change for \(Dates.monthLabel(month))."), tone: "info")
                } else {
                    rowsSection(rows, currency: currency)
                }
            }
        }
        .groupedList()
        .navigationTitle(mode.label)
        .inlineTitle()
        .safeAreaInset(edge: .bottom) {
            Button(action: apply) {
                SlowSpinner(busy: saving, tint: .white) { applyLabel(rows.count) }
                    .fontWeight(.semibold).frame(maxWidth: .infinity, minHeight: 34)
            }
            .buttonStyle(.borderedProminent)
            .tint(["resetAvailable", "resetAssigned"].contains(mode.id) ? .urNegative : .urAccent)
            // What it would do is shown for the budget as it stands before it applies: not while
            // an earlier snapshot's preview is held.
            .disabled(rows.isEmpty || previewed.held)
            .lockedWhileSaving(saving)
            .padding()
            .background(.bar)
        }
        .pageProgress(previewed)
        // A preview worked out again (the budget changed under it) moves to its new figures.
        .loadPage("quickAssign.preview", scope: PreviewScope(mode: mode.id, categories: categories, month: month, limit: limited),
                  version: store.version, into: $previewed) { [mode, categories, limited, choosing] in
            guard let budget = store.budget else { throw CancellationError() }
            var params = quickAssignParams(budget, month: month, mode: mode.id, categories: categories, limit: limited)
            params["previewMonth"] = .string(month)
            var result = try await store.query("workflow", params)
            if choosing, let categories {
                result["funding"] = try await store.query("underfundedPreview", QuickAssignLimit.previewParams(month: month, categories: categories, limit: limited))
            }
            // The day it was worked out on, sent back at apply (funding.rs reads the day).
            result["previewDay"] = params["action"]["expectedAsOfDate"]
            return result
        }
    }

    /// "Only use available money", and whether to keep the choice for this budget's groups.
    private func limitSection(_ limit: Binding<Bool>) -> some View {
        let remembered = QuickAssignLimit.remembered(store.budgetKey)
        return Section {
            Toggle("Only use available money", isOn: limit)
            Toggle("Remember for this budget", isOn: Binding(get: { remember ?? (remembered != nil) }, set: { remember = $0 }))
            if remembered != nil {
                Button("Reset") {
                    QuickAssignLimit.remember(nil, for: store.budgetKey)
                    remember = false
                    limit.wrappedValue = true
                }
            }
        } footer: {
            Text(limit.wrappedValue ? "It assigns no more than Unassigned can spare; the rest stays needed."
                                    : "It assigns everything still needed, even beyond what Unassigned holds.")
        }
    }

    /// What stays needed once it's applied, and what of Unassigned later months hold back.
    private func fundingSection(_ funding: JSON, currency: String) -> some View {
        Section {
            ValueRow(title: String(localized: "Still needed"), value: money(funding.long("remainingNeed"), currency),
                     subtitle: String(localized: "Needed now \(money(funding.long("neededBefore"), currency))"))
        } footer: {
            if funding.long("protected") > 0 {
                let held = money(funding.long("protected"), currency), safe = money(funding.long("capacity"), currency)
                Text(amounts: String(localized: "\(held) of Unassigned is held for what later months already have assigned, so \(safe) can be assigned safely now."))
            }
        }
    }

    // MARK: Parts

    private func figuresSection(_ after: JSON, summary: JSON, assigns: Int64, returns: Int64, changed: Int, visible: Int,
                                currency: String) -> some View {
        let returning = returns > assigns
        let net = money(returning ? returns - assigns : assigns - returns, currency)
        let unassigned = AppLanguage.change(money(summary.long("readyToAssign"), currency), money(after.long("readyToAssign"), currency))
        return Section {
            HStack(alignment: .top) {
                Figure(label: returning ? String(localized: "Returns") : String(localized: "Assigns"), value: net,
                       color: returning ? .urNegative : .urPositive)
                Spacer()
                Figure(label: String(localized: "Unassigned"), value: unassigned,
                       color: after.long("readyToAssign") < 0 ? .urNegative : .primary, alignment: .trailing)
            }
        } header: {
            // The eye, only while amounts are hidden: what the change does can be checked without
            // turning Hide amounts off everywhere.
            if AmountPrivacy.shared.hidden {
                HStack {
                    Spacer()
                    AmountRevealButton(reveal: reveal).textCase(nil)
                }
            }
        } footer: {
            Text("\(changed) of \(visible) categories change.")
        }
    }

    private func rowsSection(_ rows: [QuickRow], currency: String) -> some View {
        Section {
            ForEach(rows) { row in
                let change = row.after - row.before
                ValueRow(title: row.name, value: plus(change, currency),
                         subtitle: rowDetail(row, currency: currency), color: change > 0 ? .urPositive : .urNegative)
            }
        }
    }

    /// "120.00 → 150.00 · Available 30.00".
    private func rowDetail(_ row: QuickRow, currency: String) -> String {
        let change = AppLanguage.change(money(row.before, currency), money(row.after, currency))
        return String(localized: "\(change) · Available \(money(row.availableAfter, currency))")
    }

    /// A figure as the review shows it: exact while its eye holds, else as the app writes it (the
    /// mask while amounts are hidden). Every figure of the review goes through these two.
    private func money(_ cents: Int64, _ currency: String) -> String {
        reveal.revealed ? exactMoney(cents, currency) : Money.format(cents, currency: currency)
    }

    /// A change with its "+", as `Money.plus` writes it, under the same eye.
    private func plus(_ cents: Int64, _ currency: String) -> String {
        guard reveal.revealed else { return Money.plus(cents, currency: currency) }
        return cents > 0 ? AppLanguage.leftToRight("+" + Money.plainExact(cents, currency: currency)) : exactMoney(cents, currency)
    }

    /// Which categories the option works on, under its explanation.
    private func scopeText(visible: Int, month: String) -> String {
        let label = Dates.monthLabel(month)
        guard let scope else { return String(localized: "All \(visible) visible categories in \(label).", locale: .app) }
        return String(localized: "The \(visible) categories in \(scope), for \(label).", locale: .app)
    }

    private func applyLabel(_ count: Int) -> Text {
        count == 0 ? Text("Nothing to apply") : Text("Apply to \(count) categories")
    }

    private func changedRows(_ result: JSON) -> [QuickRow] {
        guard let budget = store.budget else { return [] }
        var before: [String: JSON] = [:]
        for row in store.summary?.rows("categories") ?? [] { before[row.text("id")] = row }
        var after: [String: JSON] = [:]
        for row in result["summary"].rows("categories") { after[row.text("id")] = row }
        return orderedGroups(budget).flatMap(\.categories).compactMap { c in
            let id = c.text("id")
            let b = before[id]?.long("assigned") ?? 0
            let a = after[id]?.long("assigned") ?? b
            return a == b ? nil : QuickRow(id: id, name: c.text("name"), before: b, after: a, availableAfter: after[id]?.long("available") ?? 0)
        }
    }

    private func apply() {
        guard let budget = store.budget else { return }
        var params = quickAssignParams(budget, month: store.month, mode: mode.id, categories: categories, limit: limited)
        // A group's Underfunded applies only as its preview showed, and keeps the choice if asked.
        let funding = choosing ? preview?["funding"] : nil
        let figured = funding?.isObject == true
        if let funding, figured { params = QuickAssignLimit.expecting(params, changes: funding.rows("changes")) }
        // A preview from before midnight is refused, not applied with another day's figures.
        if let day = preview?["previewDay"].string, !day.isEmpty { params["action"]["expectedAsOfDate"] = .string(day) }
        let rows = preview.map(changedRows) ?? []
        let change = rows.reduce(Int64(0)) { $0 + $1.after - $1.before }
        let budgetKey = store.budgetKey
        let keep = remember ?? (QuickAssignLimit.remembered(budgetKey) != nil)
        let limited = limited
        attempt($applyError, saving: $saving) {
            try await store.committing("workflow", params)
            if figured { QuickAssignLimit.remember(keep ? limited : nil, for: budgetKey) }
            // The toast outlives the review and its eye: masked while amounts are hidden.
            let amount = Money.format(Int64(change.magnitude), currency: store.currency)
            store.showToast(change >= 0 ? String(localized: "\(mode.label): assigned \(amount).")
                                        : String(localized: "\(mode.label): returned \(amount)."), undo: true)
            done()
        }
    }

    /// What an option does, in words, for this month (desktop QuickAssign.tsx explain).
    private func explain(_ mode: String, _ month: String) -> String {
        let now = Dates.monthName(month)
        let last = Dates.monthName(Dates.addMonths(month, -1))
        switch mode {
        case "underfunded" where !limited:
            return String(localized: "Assigns what each category still needs for its \(now) target, and moves money to what's overspent. Overspent categories go first, then the targets due soonest.")
        case "underfunded":
            return String(localized: "Assigns what each category still needs for its \(now) target, and moves money to what's overspent. It never assigns more than Unassigned holds: overspent categories go first, then the targets due soonest, then the money set aside for cards.")
        case "assignedLastMonth":
            return String(localized: "Replaces each category's \(now) assignment with what you assigned to it in \(last).")
        case "spentLastMonth":
            return String(localized: "Replaces each category's \(now) assignment with what it spent in \(last). Categories that spent nothing get 0.00, and credit card payments stay as they are.")
        case "averageAssigned":
            return String(localized: "Replaces each category's \(now) assignment with its average monthly assignment over the last 12 months.")
        case "averageSpent":
            return String(localized: "Replaces each category's \(now) assignment with its average monthly spending over the last 12 months. Credit card payments stay as they are.")
        case "reduceOverfunding":
            return String(localized: "Lowers the \(now) assignment of categories holding more than their target needs, and returns the extra to Unassigned.")
        case "resetAvailable":
            return String(localized: "Changes each category's \(now) assignment so its Available becomes 0.00. Money set aside, including what carried over from \(last), returns to Unassigned.")
        case "resetAssigned":
            return String(localized: "Sets each category's \(now) assignment to 0.00. Carried-over money and spending stay, so each Available drops by what was assigned.")
        default: return ""
        }
    }
}
