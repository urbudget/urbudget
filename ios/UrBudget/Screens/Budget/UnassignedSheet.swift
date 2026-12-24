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

/// What the month's targets add up to (Request 68): the engine's `monthFunding` over the visible
/// categories (domain.rs `MonthFunding`), from the same figures as each budget row's bar and the
/// budget's views. Nothing here is worked out again.
struct MonthFunding: Equatable {
    /// What the active targets require this month, and how much of that is funded: each
    /// category's funded part counts no more than it requires, so the two meet only once all are.
    var required: Int64 = 0
    var funded: Int64 = 0
    /// Categories with an active target (not snoozed, something required this month), and how
    /// many of them are funded.
    var targets = 0
    var met = 0
    /// Still needed this month, what's overspent included.
    var needed: Int64 = 0
    var overspent: Int64 = 0
    var overspentCount = 0
    /// Held beyond what targets need, and in how many categories, as the Overfunded view counts.
    var extra: Int64 = 0
    var extraCount = 0
    /// What the month's targets ask before carryover and this month's assignments.
    var monthTargets: Int64 = 0
    /// Whole percent funded, rounded down, so it says 100 only once every target is funded.
    var percent = 100
    /// The income expected in the month (its own, else the budget's), and what it leaves after
    /// the month's targets (below zero when they ask for more); nil when none is set.
    var expectedIncome: Int64?
    var leftAfterTargets: Int64?

    init(summary: JSON) {
        let f = summary["monthFunding"]
        required = f.long("required")
        funded = f.long("funded")
        targets = Int(f.long("targets"))
        met = Int(f.long("met"))
        needed = f.long("needed")
        overspent = f.long("overspent")
        overspentCount = Int(f.long("overspentCount"))
        extra = f.long("extra")
        extraCount = Int(f.long("extraCount"))
        monthTargets = f.long("monthTargets")
        percent = Int(f.long("percent"))
        expectedIncome = f["expectedIncome"].isNull ? nil : f.long("expectedIncome")
        leftAfterTargets = f["leftAfterTargets"].isNull ? nil : f.long("leftAfterTargets")
    }
}

/// `sentence` with `amount` in bold where it stands (an option's "45.00 to categories"), for
/// `Text(amounts:)`. `ink` colours the amount too, when the rest of the line is quieter.
func emphasizing(_ amount: String, in sentence: String, ink: Color? = nil) -> AttributedString {
    var text = AttributedString(sentence)
    if let range = text.range(of: amount) {
        text[range].inlinePresentationIntent = .stronglyEmphasized
        if let ink { text[range].foregroundColor = ink }
    }
    return text
}

/// Unassigned's sheet, the month at a glance (Request 68, as desktop's This month). It leads with
/// what most people come for: how much of the month's targets is funded, what's still needed with
/// one button to fund it, and what's held beyond the targets, beside the month's targets and
/// expected income. The other Quick assign options and how Available adds up fold away,
/// remembered open for those who use them; then the month's recent changes.
struct UnassignedSheet: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var typeSize
    var assignTo: () -> Void
    var editIncome: () -> Void
    /// Closes the sheet and shows the budget in one of its views ("overspent", "overfunded"); none
    /// where there's no budget list behind it (the check-in).
    var showView: ((String) -> Void)? = nil
    /// What each Quick assign option would change, kept per month, so the sheet opens with them.
    @State private var outcomes = Loaded<[String: Int64]>()
    @State private var allChanges = false
    /// Cash age in days (-1 when there isn't one yet), kept per month.
    @State private var age = Loaded<Int64>()
    private var cashAge: Int64? { age.value }
    /// How Unassigned adds up, for the month shown (GuideLearn.swift).
    @State private var explanation: GuideExplanation?
    @State private var lesson: GuideLessonRequest?
    /// The option previews opened: from their rows, Fund targets and Return to Unassigned.
    @State private var path: [QuickMode] = []
    /// The folds, closed until opened, then remembered open on this device.
    @AppStorage("unassigned.moreWaysOpen") private var moreOpen = false
    @AppStorage("unassigned.sumsOpen") private var sumsOpen = false

    var body: some View {
        let currency = store.currency
        let month = store.month
        let summary = store.summary ?? [:]
        let budget = store.budget ?? [:]
        let rta = summary.long("readyToAssign")
        let funding = MonthFunding(summary: summary)
        let changes = Array(budget.rows("moneyMoves").filter { $0.text("month") == month }.reversed())
        let note = budget.rows("ynabMonths").first { $0.text("month").hasPrefix(month) }?.text("note") ?? ""
        return NavigationStack(path: $path) {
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
                targetsSection(funding, month: month, note: note, currency: currency)
                moreWaysSection(currency: currency)
                sumsSection(summary, currency: currency)
                // The sum's figures explained, under them while that fold is open. The button at
                // the top assigns, so the explanation's own Assign is left out.
                if sumsOpen, let explanation {
                    GuideExplainSection(explanation: explanation, skip: ["assign"], act: { _ in assignTo() },
                                        learn: { lesson = GuideLessonRequest(lesson: $0) })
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

    /// How much of the month's targets is funded, what's still needed with the button that funds
    /// it, what's held beyond the targets, then the month's targets beside expected income.
    private func targetsSection(_ funding: MonthFunding, month: String, note: String, currency: String) -> some View {
        let income = funding.expectedIncome
        let expected = income.map { money($0, currency) } ?? String(localized: "Add")
        let comparison = incomeComparison(left: funding.leftAfterTargets, currency: currency)
        return Section {
            VStack(alignment: .leading, spacing: 12) {
                if funding.targets > 0 {
                    // The rows' own bar: orange while short, soft green once every target is funded.
                    TargetBar(progress: funding.percent, status: funding.percent >= 100 ? "positive" : "underfunded")
                        .accessibilityElement(children: .ignore)
                        .accessibilityLabel(Text("Targets funded"))
                        .accessibilityValue(Text("\(funding.percent)% funded"))
                }
                if funding.needed > 0 {
                    neededLines(funding, currency: currency)
                } else if funding.targets > 0 {
                    Label("Every target has what it needs this month", systemImage: "checkmark.circle.fill")
                        .font(.subheadline.weight(.medium)).foregroundStyle(Color.urPositive)
                } else {
                    Text("No targets yet. Give a category a target, and this shows how much of the month's targets is funded.")
                        .font(.subheadline).foregroundStyle(Color.secondary)
                }
            }
            .padding(.vertical, 6)
            if funding.extraCount > 0 { extraLines(funding, currency: currency) }
            ValueRow(title: String(localized: "\(Dates.shortMonthLabel(month)) targets"), value: money(funding.monthTargets, currency))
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
        } header: {
            line(spacing: 2) {
                Text("Targets")
                if !stacked { Spacer(minLength: 8) }
                if funding.targets > 0 {
                    Text("\(funding.met) of \(funding.targets) funded").monospacedDigit().textCase(nil)
                }
            }
        }
    }

    /// What's still needed, large, with Fund targets beside it (under it at accessibility sizes),
    /// then what Unassigned can give of it and what of it is overspent.
    @ViewBuilder private func neededLines(_ funding: MonthFunding, currency: String) -> some View {
        let fund = outcomes.value?["underfunded"]
        // What Fund targets would assign: all that's needed, or what Unassigned can give of it.
        let covers = fund.map { max(0, $0) }
        let nothing = covers == 0 || outcomes.value?[quickAssignChanges("underfunded")] == 0
        line(spacing: 10, alignment: .center) {
            VStack(alignment: .leading, spacing: 0) {
                Text(amounts: money(funding.needed, currency)).font(.title2.weight(.bold)).monospacedDigit()
                    .lineLimit(1).minimumScaleFactor(0.6)
                Text("still needed this month").font(.subheadline).foregroundStyle(Color.secondary)
            }
            // Both lines as tall as they need, so neither is cut short or shrunk for the other.
            .fixedSize(horizontal: false, vertical: true)
            .accessibilityElement(children: .combine)
            if !stacked { Spacer(minLength: 0) }
            Button { if let mode = quickMode("underfunded", titled: String(localized: "Fund targets")) { path.append(mode) } } label: {
                SlowSpinner(busy: outcomes.waiting, tint: .white) { Text("Fund targets").fontWeight(.semibold) }
            }
            .buttonStyle(.borderedProminent)
            .buttonBorderShape(.capsule)
            .controlSize(.small)
            .disabled(nothing)
            .heldStill(outcomes.held)
        }
        if let covers {
            if nothing {
                Text("Unassigned has nothing left to fund them. Move money from a category that has more than it needs.")
                    .font(.footnote).foregroundStyle(Color.secondary)
            } else if covers < funding.needed {
                Text(amounts: String(localized: "Unassigned covers \(money(covers, currency)) of it."))
                    .font(.footnote).foregroundStyle(Color.secondary)
            }
        }
        if funding.overspent > 0 {
            line(spacing: 4) {
                Text(amounts: String(localized: "Includes \(money(funding.overspent, currency)) overspent in \(funding.overspentCount) categories.", locale: .app))
                    .foregroundStyle(Color.urNegative)
                if !stacked { Spacer(minLength: 8) }
                if let showView {
                    Button("Show") { showView("overspent") }.fontWeight(.semibold).buttonStyle(.borderless)
                        .accessibilityLabel(Text("Show overspent categories"))
                }
            }
            .font(.footnote)
        }
    }

    /// What's held beyond the targets, with the categories holding it and a way to give it back.
    private func extraLines(_ funding: MonthFunding, currency: String) -> some View {
        let amount = money(funding.extra, currency)
        let sentence = String(localized: "\(funding.extraCount) categories have \(amount) more than needed.", locale: .app)
        let returns = outcomes.value?[quickAssignChanges("reduceOverfunding")]
        return VStack(alignment: .leading, spacing: 8) {
            Text(amounts: emphasizing(amount, in: sentence, ink: .primary)).font(.subheadline).foregroundStyle(Color.secondary)
            line(spacing: 8, across: 20) {
                if let showView {
                    Button("Show") { showView("overfunded") }
                        .accessibilityLabel(Text("Show categories with more than needed"))
                }
                Button { if let mode = quickMode("reduceOverfunding", titled: String(localized: "Return to Unassigned")) { path.append(mode) } } label: {
                    Text("Return to Unassigned").fixedSize(horizontal: false, vertical: true)
                }
                .disabled(returns == 0)
                .heldStill(outcomes.held)
            }
            .font(.subheadline.weight(.semibold))
            .buttonStyle(.borderless)
        }
        .padding(.vertical, 4)
    }

    /// Repeat past months and Clean up, folded away: Underfunded is the Targets' Fund targets, and
    /// Reduce overfunding their Return to Unassigned.
    private func moreWaysSection(currency: String) -> some View {
        Section {
            DisclosureGroup(isExpanded: $moreOpen) {
                Text("Each option shows its changes before anything is assigned.").font(.footnote).foregroundStyle(Color.secondary)
                    .listRowSeparator(.hidden, edges: .bottom)
                ForEach(["Repeat past months", "Clean up"], id: \.self) { group in
                    // A group's name heads its options, with no line between them.
                    Text(quickAssignGroupName(group)).font(.footnote.weight(.semibold)).foregroundStyle(Color.secondary)
                        .padding(.top, 6)
                        .accessibilityAddTraits(.isHeader)
                        .listRowSeparator(.hidden, edges: .bottom)
                    ForEach(quickAssignModes.filter { $0.group == group && $0.id != "reduceOverfunding" }) { mode in
                        QuickModeRow(mode: mode, outcome: outcomes.value?[mode.id], changes: outcomes.value?[quickAssignChanges(mode.id)], currency: currency)
                    }
                    .heldStill(outcomes.held)
                }
            } label: {
                Text("More ways to assign").fontWeight(.medium)
            }
        }
    }

    /// How Available adds up, folded away with Available beside its name. Every category's figures,
    /// hidden ones too, so the four add up (desktop BudgetInspector); Activity and Available with
    /// the spending that still needs a category.
    private func sumsSection(_ summary: JSON, currency: String) -> some View {
        let activity = summary.long("activityWithUncategorized")
        let available = summary.long("availableWithUncategorized")
        return Section {
            DisclosureGroup(isExpanded: $sumsOpen) {
                ValueRow(title: String(localized: "Carried over"), value: money(summary.long("carried"), currency))
                ValueRow(title: String(localized: "Income this month"), value: money(summary.long("income"), currency))
                if summary.long("depositTransfers") != 0 {
                    ValueRow(title: String(localized: "Term deposits"), value: money(summary.long("depositTransfers"), currency))
                }
                ValueRow(title: String(localized: "Assigned"), value: money(summary.long("assigned"), currency))
                ValueRow(title: String(localized: "Activity"), value: money(activity, currency))
                ValueRow(title: String(localized: "Available"), value: money(available, currency), color: available < 0 ? .urNegative : .primary)
                ValueRow(title: String(localized: "Cash Age"), value: cashAgeText, subtitle: String(localized: "How long money waits before you spend it"))
            } label: {
                line(spacing: 2) {
                    Text("How Available adds up").fontWeight(.medium)
                    if !stacked { Spacer(minLength: 8) }
                    // Open, Available is the last of its figures.
                    if !sumsOpen {
                        Text(amounts: money(available, currency)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.7)
                            .foregroundStyle(available < 0 ? Color.urNegative : Color.secondary)
                    }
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

    // MARK: Parts

    /// At accessibility sizes a line's parts go one under another, so words aren't broken mid-word.
    private var stacked: Bool { typeSize.isAccessibilitySize }

    /// `spacing` between the parts one under another, `across` between them side by side.
    private func line(spacing: CGFloat, across: CGFloat = 12, alignment: VerticalAlignment = .firstTextBaseline,
                      @ViewBuilder _ content: () -> some View) -> some View {
        let layout = stacked ? AnyLayout(VStackLayout(alignment: .leading, spacing: spacing))
            : AnyLayout(HStackLayout(alignment: alignment, spacing: across))
        return layout(content)
    }

    // MARK: Words

    private func quickMode(_ id: String) -> QuickMode? { quickAssignModes.first { $0.id == id } }

    /// An option as the Targets card's button names it: its preview is titled after the button
    /// that opened it ("Fund targets", not "Underfunded").
    private func quickMode(_ id: String, titled title: String) -> QuickMode? {
        quickMode(id).map { mode in
            var named = mode
            named.label = title
            return named
        }
    }

    /// Cash age in days, "—" when there's none yet.
    private var cashAgeText: String {
        guard let cashAge else { return "…" }
        return cashAge < 0 ? "—" : String(localized: "\(Int(cashAge)) days", locale: .app)
    }

    /// Expected income against this month's targets: what it leaves after them, the engine's.
    private func incomeComparison(left: Int64?, currency: String) -> String {
        guard let left else { return String(localized: "Compare your targets with what you expect to earn") }
        if left < 0 { return String(localized: "Targets are \(money(-left, currency)) more than expected income") }
        return String(localized: "\(money(left, currency)) left after targets")
    }
}

/// What each Quick assign option would change in total (for `categories`, or every visible one),
/// worked out while a sheet is open: the engine's `autoAssignOptions`, every option at once, each
/// with what it adds to the month's Assigned and how many categories it changes (an option can
/// take from some what it gives to others and leave the month's total as it was). An option that
/// can't run has none. `underfundedLimit`: whether Underfunded keeps to the money there is (a
/// group's choice; every category's always does).
@MainActor func quickAssignOutcomes(_ store: BudgetStore, categories: [String]? = nil, underfundedLimit: Bool = true) async throws -> [String: Int64] {
    guard let budget = store.budget else { throw CancellationError() }
    let params = quickAssignReadParams(budget, month: store.month, categories: categories, limit: underfundedLimit)
    guard !params["categories"].array.isEmpty else { return [:] }
    let options = try await store.query("autoAssignOptions", params)
    var found: [String: Int64] = [:]
    for mode in quickAssignModes where options[mode.id].isObject {
        found[mode.id] = options[mode.id].long("net")
        found[quickAssignChanges(mode.id)] = options[mode.id].long("count")
    }
    return found
}

/// The Quick assign reads' parameters (quick_assign.rs `autoAssignPreview` with a `mode`,
/// `autoAssignOptions` without): the `autoAssign` action's own, on the day it would carry.
func quickAssignReadParams(_ budget: JSON, month: String, mode: String? = nil, categories: [String]? = nil, limit: Bool = true) -> JSON {
    let action = quickAssignParams(budget, month: month, mode: mode ?? "", categories: categories, limit: limit)["action"]
    var params: JSON = ["month": .string(month), "categories": action["categories"], "limitToAvailable": .bool(limit),
                        "asOfMonth": action["expectedAsOfMonth"], "asOfDate": action["expectedAsOfDate"]]
    if let mode { params["mode"] = .string(mode) }
    return params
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

    /// Underfunded's action with the changes its preview showed, each from what the category had
    /// then to what it would have: the engine refuses it, rather than doing something else, once
    /// the budget has changed (the same end amount from another start is another change).
    static func expecting(_ params: JSON, changes: [JSON], unassignedAfter: Int64, funding: JSON? = nil) -> JSON {
        var params = params
        params["action"]["expectedUnassignedAfter"] = .int(unassignedAfter)
        if let funding {
            var expected: JSON = ["futureReadyToAssign": funding["futureReadyToAssign"], "futureShortfalls": funding["futureShortfalls"]]
            if case .int = funding["capacity"] { expected["capacity"] = funding["capacity"] }
            params["action"]["expectedFunding"] = expected
        }
        params["action"]["expectedChanges"] = .array(changes.map { change in
            var expected: JSON = ["id": .string(change.text("id")), "after": .int(change.long("after"))]
            if case .int(let before) = change["before"] { expected["before"] = .int(before) }
            return expected
        })
        return params
    }
}

/// A Quick assign option: its name, what it would change and where the money goes ("45.00 to
/// categories", "45.00 back to Unassigned"), then what it does, so the list reads without opening
/// each one (Request 68, desktop QuickOption). It opens its preview unless it changes nothing.
private struct QuickModeRow: View {
    var mode: QuickMode
    var outcome: Int64?
    /// How many categories it would change; with none it changes nothing.
    var changes: Int64?
    var currency: String

    /// It would change nothing: no category's amount, so not the total either.
    private var idle: Bool { outcome == 0 && (changes ?? 0) == 0 }

    var body: some View {
        // Always a link, turned off when it would change nothing, so the row keeps its shape as
        // what it would do is worked out.
        NavigationLink(value: mode) {
            VStack(alignment: .leading, spacing: 2) {
                Text(mode.label).foregroundStyle(idle ? Color.secondary : Color.primary)
                effect
                Text(mode.hint).font(.footnote).foregroundStyle(Color.secondary)
            }
            .padding(.vertical, 2)
        }
        .disabled(idle)
    }

    /// What it would change. The figures of all the options arrive together: set plainly, not
    /// rolled digit by digit. Assigning more is the notable direction; giving back stays quiet.
    @ViewBuilder private var effect: some View {
        if let outcome, !idle {
            let amount = money(Int64(outcome.magnitude), currency)
            let words = outcome >= 0 ? String(localized: "\(amount) to categories") : String(localized: "\(amount) back to Unassigned")
            Text(amounts: emphasizing(amount, in: words)).font(.subheadline).monospacedDigit()
                .foregroundStyle(outcome > 0 ? Color.urPositive : Color.secondary)
        } else {
            (outcome == nil ? Text(verbatim: "…") : Text("No change")).font(.subheadline).foregroundStyle(Color.secondary.opacity(0.7))
        }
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
        let visible = categories?.count ?? (store.budget?.rows("categories") ?? []).count { !$0.flag("hidden") }
        let rows = preview.map(changedRows) ?? []
        return AppList {
            Section {
                Text(explain(mode.id, month)).foregroundStyle(Color.secondary)
            } footer: {
                Text(scopeText(visible: visible, month: month))
            }
            if choosing, let limit { limitSection(limit) }
            if let failed { FormErrorView(message: failed) }
            if let preview {
                figuresSection(preview, changed: rows.count, visible: visible, currency: currency)
                if preview["funding"].isObject { fundingSection(preview["funding"], currency: currency) }
                if preview.long("unassignedAfter") < 0 {
                    Notice(text: String(localized: "This assigns more than you have: Unassigned would be \(money(preview.long("unassignedAfter"), currency))."),
                           tone: "negative", icon: "exclamationmark.triangle.fill")
                }
                let overspent = preview.long("overspentAfter")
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
            // What it changes, its totals, Unassigned before and after (quick_assign.rs `autoAssignPreview`).
            let params = quickAssignReadParams(budget, month: month, mode: mode.id, categories: categories, limit: limited)
            var result = try await store.query("autoAssignPreview", params)
            if choosing, let categories {
                result["funding"] = try await store.query("underfundedPreview", QuickAssignLimit.previewParams(month: month, categories: categories, limit: limited))
            }
            // The day it was worked out on, sent back at apply (funding.rs reads the day).
            result["previewDay"] = params["asOfDate"]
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

    private func figuresSection(_ preview: JSON, changed: Int, visible: Int, currency: String) -> some View {
        let assigns = preview.long("assigns"), returns = preview.long("returns"), after = preview.long("unassignedAfter")
        let returning = returns > assigns
        let net = money(returning ? returns - assigns : assigns - returns, currency)
        let unassigned = AppLanguage.change(money(preview.long("unassignedBefore"), currency), money(after, currency))
        return Section {
            HStack(alignment: .top) {
                Figure(label: returning ? String(localized: "Returns") : String(localized: "Assigns"), value: net,
                       color: returning ? .urNegative : .urPositive)
                Spacer()
                Figure(label: String(localized: "Unassigned"), value: unassigned,
                       color: after < 0 ? .urNegative : .primary, alignment: .trailing)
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

    /// The categories the preview changes, in Budget's order, named.
    private func changedRows(_ preview: JSON) -> [QuickRow] {
        guard let budget = store.budget else { return [] }
        var changes: [String: JSON] = [:]
        for change in preview.rows("changes") { changes[change.text("id")] = change }
        return orderedGroups(budget).flatMap(\.categories).compactMap { c in
            guard let change = changes[c.text("id")] else { return nil }
            return QuickRow(id: c.text("id"), name: c.text("name"), before: change.long("before"), after: change.long("after"),
                            availableAfter: change.long("availableAfter"))
        }
    }

    private func apply() {
        guard let budget = store.budget else { return }
        var params = quickAssignParams(budget, month: store.month, mode: mode.id, categories: categories, limit: limited)
        // Bind both group and whole-budget approvals to the figures on screen.
        let funding = choosing ? preview?["funding"] : nil
        let figured = funding?.isObject == true
        if let funding, figured {
            params = QuickAssignLimit.expecting(params, changes: funding.rows("changes"), unassignedAfter: funding.long("unassignedAfter"), funding: funding)
        } else if mode.id == "underfunded" {
            guard let preview, preview.has("unassignedAfter"), !previewed.held else { return }
            params = QuickAssignLimit.expecting(params, changes: preview.rows("changes"), unassignedAfter: preview.long("unassignedAfter"), funding: preview)
        }
        // A preview from before midnight is refused, not applied with another day's figures.
        if let day = preview?["previewDay"].string, !day.isEmpty { params["action"]["expectedAsOfDate"] = .string(day) }
        let change = preview?.long("net") ?? 0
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
