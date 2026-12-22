import SwiftUI

/// A category sheet's row for its subcategories (Request 35): the active ones named, a step in to
/// manage them. Only an ordinary spending category has any.
struct SubcategoriesSection: View {
    @Environment(BudgetStore.self) private var store
    var categoryId: String

    var body: some View {
        let index = store.subcategories
        if index.canHaveChildren(categoryId) {
            let active = index.activeChildren(categoryId)
            Section {
                NavigationLink(value: CategoryRoute.subcategories) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Subcategories")
                        if !active.isEmpty {
                            // Listed in the app's language, not the phone's.
                            Text(AppLanguage.list(active.map(index.displayName))).font(.footnote).foregroundStyle(Color.secondary).lineLimit(2)
                        }
                    }
                }
            }
        }
    }
}

/// A category's subcategories: add, rename, archive and restore them (the engine's
/// createSubcategory, renameSubcategory and setSubcategoryArchived). They're labels on its
/// spending: money, targets and Available stay the category's, so there's no delete and no
/// moving one to another category. Active ones in their saved order, archived ones behind a
/// disclosure.
struct SubcategoriesView: View {
    @Environment(BudgetStore.self) private var store
    var categoryId: String
    @State private var name = ""
    /// A new one's id, allocated once per name: a retry after a failure is the same subcategory, never a second.
    @State private var pending = (name: "", id: SubcategoriesView.newId())
    @State private var renaming: Subcategory?
    @State private var renameText = ""
    @State private var showArchived = false
    @State private var error: String?
    @State private var saving = false
    /// Learn's lesson on subcategories, from Learn more (guide/content.rs).
    @State private var lesson: GuideLessonRequest?

    private static func newId() -> String { SubcategoryActions.newId() }

    var body: some View {
        let index = store.subcategories
        let all = index.children(categoryId)
        let active = all.filter { !$0.archived }
        let archived = all.filter(\.archived)
        let categoryName = store.budget?.row("categories", id: categoryId)?.text("name") ?? ""
        AppList {
            Section {
                ForEach(active, id: \.id) { s in
                    let shown = index.displayName(s)
                    HStack {
                        Text(shown)
                        Spacer()
                        Button { renameText = s.name; renaming = s } label: { Image(systemName: "pencil") }
                            .buttonStyle(.borderless).frame(minWidth: 44, minHeight: 44)
                            .accessibilityLabel(Text("Rename \(shown)"))
                        Button { setArchived(s, true) } label: { Image(systemName: "archivebox") }
                            .buttonStyle(.borderless).frame(minWidth: 44, minHeight: 44)
                            .accessibilityLabel(Text("Archive \(shown)"))
                    }
                }
                HStack {
                    TextField("New subcategory", text: $name).submitLabel(.done).onSubmit(add)
                        .accessibilityIdentifier("subcategory-new")
                    // Only the button adds, not a tap anywhere on the row (as PayeesView's rows).
                    Button("Add", action: add).disabled(name.trimmingCharacters(in: .whitespaces).isEmpty || saving)
                        .buttonStyle(.borderless)
                }
                FormErrorView(message: error)
            } footer: {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Every subcategory spends from \(categoryName): its money, target and Available stay the category’s.")
                    // Learn's example of Food with Groceries and Coffee (Request 35).
                    Button("Learn more") { lesson = GuideLessonRequest(lesson: "subcategories") }
                        .font(.footnote.weight(.semibold)).buttonStyle(.borderless)
                        .accessibilityIdentifier("subcategory-learn")
                }
            }
            if !archived.isEmpty {
                Section {
                    DisclosureGroup(isExpanded: $showArchived) {
                        ForEach(archived, id: \.id) { s in
                            let shown = index.displayName(s)
                            HStack {
                                Text(shown).foregroundStyle(Color.secondary)
                                Spacer()
                                Button { setArchived(s, false) } label: { Image(systemName: "arrow.uturn.backward") }
                                    .buttonStyle(.borderless).frame(minWidth: 44, minHeight: 44)
                                    .accessibilityLabel(Text("Restore \(shown)"))
                            }
                        }
                    } label: {
                        Text("\(archived.count) archived")
                    }
                }
            }
        }
        .groupedList()
        .navigationTitle("Subcategories")
        .inlineTitle()
        .sheet(item: $lesson) { GuideLesson(lesson: $0.lesson, ending: .done, amount: { money($0, store.currency) }) }
        .alert("Rename subcategory", isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } })) {
            TextField("Name", text: $renameText)
            Button("Cancel", role: .cancel) { renaming = nil }
            Button("Save") {
                guard let s = renaming else { return }
                let trimmed = renameText.trimmingCharacters(in: .whitespaces)
                renaming = nil
                guard let action = SubcategoryActions.rename(s, to: trimmed) else { return }
                run(action, SubcategoryActions.renamed(trimmed))
            }
            .disabled(renameText.trimmingCharacters(in: .whitespaces).isEmpty)
        }
    }

    private func add() {
        let trimmed = name.trimmingCharacters(in: .whitespaces)
        guard !trimmed.isEmpty else { return }
        if pending.name != trimmed { pending = (trimmed, Self.newId()) }
        let categoryName = store.budget?.row("categories", id: categoryId)?.text("name") ?? ""
        run(SubcategoryActions.create(id: pending.id, categoryId: categoryId, name: trimmed), SubcategoryActions.added(trimmed, to: categoryName)) {
            name = ""
            pending = ("", Self.newId())
        }
    }

    private func setArchived(_ s: Subcategory, _ archived: Bool) {
        run(SubcategoryActions.archive(s, archived), SubcategoryActions.archived(s, archived))
    }

    /// The engine's refusal (a name already used, say) shows under the list; what was typed stays.
    private func run(_ action: JSON, _ message: String, done: @escaping @MainActor () -> Void = {}) {
        attempt($error, saving: $saving) {
            try await store.committingWorkflow(action)
            store.showToast(message)
            done()
        }
    }
}

// MARK: Subcategories in the budget (Request 35, docs/plans/2026-12-17-implementation/subcategory-budget-rows.md)

/// The Subcategories settings' own actions, which the budget's rows and its Add subcategory sheet
/// make too: the same engine workflows, with the same messages.
enum SubcategoryActions {
    static func newId() -> String { "sc-\(UUID().uuidString.lowercased())" }

    static func create(id: String, categoryId: String, name: String) -> JSON {
        ["type": "createSubcategory", "id": .string(id), "categoryId": .string(categoryId), "name": .string(name)]
    }

    /// Nothing to save for an empty name or the one it has.
    static func rename(_ s: Subcategory, to name: String) -> JSON? {
        let trimmed = name.trimmingCharacters(in: .whitespaces)
        guard !trimmed.isEmpty, trimmed != s.name else { return nil }
        return ["type": "renameSubcategory", "id": .string(s.id), "name": .string(trimmed)]
    }

    static func archive(_ s: Subcategory, _ archived: Bool) -> JSON {
        ["type": "setSubcategoryArchived", "id": .string(s.id), "archived": .bool(archived)]
    }

    static func added(_ name: String, to category: String) -> String { String(localized: "Added \(name) to \(category).") }
    static func renamed(_ name: String) -> String { String(localized: "Renamed to \(name).") }
    static func archived(_ s: Subcategory, _ archived: Bool) -> String {
        archived ? String(localized: "Archived \(s.name).") : String(localized: "Restored \(s.name).")
    }
}

/// One row under an open category in the budget: a subcategory's spending this month, the
/// category's own spending with none ("No subcategory"), or "+ Add subcategory". It describes
/// spending and nothing else: no Assigned, Available, target, status or warning, which stay the
/// category's.
struct SubcategoryLineModel: Identifiable, Equatable, Sendable {
    enum Kind: Hashable, Sendable { case child(String), plain, add }
    var categoryId: String
    var parentName: String
    var kind: Kind
    var name: String
    var archived = false
    /// What it spent in the budget month, as Spending signs it (spent positive, refunds negative);
    /// nil while the month is still being read: a figure is never guessed.
    var spent: Int64?

    var id: String { SubcategoryLineModel.rowId(categoryId, kind) }

    /// The register's choice of the category's lines it opens on (none for the Add row).
    var choice: SubcategoryChoice? {
        switch kind {
        case .child(let id): .child(id)
        case .plain: .plain
        case .add: nil
        }
    }

    /// A row's id in the budget's list, told apart from a category's (its id) by a prefix no id has.
    private static let prefix = "subcategory\u{1F}"
    static func rowId(_ categoryId: String, _ kind: Kind) -> String {
        let key: String
        switch kind {
        case .child(let id): key = "c" + id
        case .plain: key = "p"
        case .add: key = "+"
        }
        return prefix + categoryId + "\u{1F}" + key
    }

    /// The category and kind a list row's id names, if it's one of these rows.
    static func parse(_ id: String) -> (categoryId: String, kind: Kind)? {
        guard id.hasPrefix(prefix) else { return nil }
        let rest = id.dropFirst(prefix.count)
        guard let cut = rest.lastIndex(of: "\u{1F}") else { return nil }
        let category = String(rest[..<cut])
        let key = rest[rest.index(after: cut)...]
        switch key.first {
        case "c": return (category, .child(String(key.dropFirst())))
        case "p" where key.count == 1: return (category, .plain)
        case "+" where key.count == 1: return (category, .add)
        default: return nil
        }
    }
}

/// A category's chevron for its subcategory rows: open or not, and how many subcategories it has
/// rows for (said after its name while closed: "Dining Out · 2").
struct SubcategoryFold: Equatable, Sendable {
    var open: Bool
    var count: Int
}

/// A category's spending by subcategory for the budget month: being read, read, or not to be had.
enum SubcategoryRead: Equatable, Sendable {
    case pending, failed
    case done(ActivitySpending)
}

/// Which categories open in the budget and what their rows are, from the subcategory index and
/// the month's read of each (`SubcategorySpending`). Pure, for the list and its tests. The same
/// rules as Android's `SubcategoryRows`.
enum SubcategoryRows {
    /// Whether a category can show subcategory rows: it can have them and has some, archived
    /// included (the same rule as the category sheet's breakdown).
    static func reads(_ index: SubcategoryIndex, _ categoryId: String) -> Bool { SubcategoryChoice.has(index, parent: categoryId) }

    /// The categories whose month to read: those with subcategories that are open, and those whose
    /// chevron waits on the read (only archived ones, which show with spending). `skip` leaves out
    /// categories that aren't shown (hidden ones while Hidden isn't, those of a folded group).
    static func wanted(_ index: SubcategoryIndex, closed: Set<String>, skip: (String) -> Bool = { _ in false }) -> [String] {
        var seen: Set<String> = []
        var out: [String] = []
        for s in index.list where seen.insert(s.categoryId).inserted {
            let id = s.categoryId
            guard reads(index, id), !skip(id) else { continue }
            if !closed.contains(id) || index.activeChildren(id).isEmpty { out.append(id) }
        }
        return out
    }

    /// The categories whose rows can't be seen, so whose month isn't read: hidden ones while
    /// Hidden doesn't show, and every one in a folded group (by its name, as the budget folds
    /// them: hidden ones are in `HiddenGroup`). As Android's `readIds`. For `wanted`'s `skip`.
    static func unseen(_ categories: [JSON], showHidden: Bool, folded: Set<String>) -> Set<String> {
        var out: Set<String> = []
        for category in categories {
            let hidden = category.flag("hidden")
            let group = hidden ? HiddenGroup : category.text("group", "Everyday")
            if hidden && !showHidden || folded.contains(group) { out.insert(category.text("id")) }
        }
        return out
    }

    /// The rows under an open category, in order: its active subcategories as the Subcategories
    /// settings list them, archived ones that spent this month (marked), No subcategory when the
    /// category spent without one, then Add subcategory. Together they're its Activity: No
    /// subcategory is Activity less the subcategories' rows, so what Activity counts beyond
    /// Spending (money moved to or from investments) is the category's own. While the month is
    /// being read the active ones show with no figure; a read that failed shows no rows.
    static func lines(_ index: SubcategoryIndex, categoryId: String, parentName: String, read: SubcategoryRead) -> [SubcategoryLineModel] {
        guard reads(index, categoryId) else { return [] }
        let spending: ActivitySpending?
        switch read {
        case .failed: return []
        case .pending: spending = nil
        case .done(let read): spending = read
        }
        var amounts: [SubcategoryChoice: Int64] = [:]
        for row in spending?.rows ?? [] { amounts[row.choice, default: 0] += row.amount }
        var out: [SubcategoryLineModel] = []
        var listed: Set<String> = []
        func line(_ id: String, _ name: String, archived: Bool) -> SubcategoryLineModel {
            listed.insert(id)
            return SubcategoryLineModel(categoryId: categoryId, parentName: parentName, kind: .child(id), name: name, archived: archived,
                                        spent: spending.map { _ in amounts[.child(id)] ?? 0 })
        }
        let children = index.children(categoryId)
        for s in children where !s.archived { out.append(line(s.id, index.displayName(s), archived: false)) }
        for s in children where s.archived && amounts[.child(s.id)] != nil { out.append(line(s.id, index.displayName(s), archived: true)) }
        // A child the read counts that this index can't place (an id defined twice): still its own
        // row, as the read names it, so the rows add up.
        for row in spending?.rows ?? [] {
            if case .child(let id) = row.choice, !listed.contains(id) { out.append(line(id, row.name, archived: row.archived)) }
        }
        guard !out.isEmpty else { return [] }
        if let spending {
            // Activity (as Spending signs it) less what the subcategories spent: the engine's `own`.
            let own = spending.own
            if amounts[.plain] != nil || own != 0 {
                out.append(SubcategoryLineModel(categoryId: categoryId, parentName: parentName, kind: .plain,
                                                name: String(localized: "No subcategory"), spent: own))
            }
        }
        if index.canHaveChildren(categoryId) {
            out.append(SubcategoryLineModel(categoryId: categoryId, parentName: parentName, kind: .add, name: String(localized: "Add subcategory")))
        }
        return out
    }

    /// A category's chevron: it has an active subcategory, or an archived one that spent this
    /// month. `count` is the subcategories it has rows for.
    static func fold(_ index: SubcategoryIndex, categoryId: String, closed: Set<String>, read: SubcategoryRead) -> SubcategoryFold? {
        guard reads(index, categoryId) else { return nil }
        let children = index.children(categoryId)
        var spent: Set<String> = []
        if case .done(let spending) = read {
            for row in spending.rows { if case .child(let id) = row.choice { spent.insert(id) } }
        }
        let count = children.count(where: { !$0.archived || spent.contains($0.id) })
        guard count > 0 else { return nil }
        return SubcategoryFold(open: !closed.contains(categoryId), count: count)
    }

    /// A row's figure: "Spent $95.00", in Spending's sign ("Spent -$15.00" when refunds were more),
    /// masked as every amount is while amounts are hidden. None while the month is being read.
    static func figure(_ line: SubcategoryLineModel, currency: String) -> String? {
        guard line.kind != .add, let spent = line.spent else { return nil }
        return String(localized: "Spent \(money(spent, currency))")
    }

    /// What VoiceOver reads for a row: its name (and Archived), its spending with the month, then
    /// whose subcategory it is: "Produce, spent $95.00 in December 2026, subcategory of Groceries".
    /// "Amount hidden" for the figure while amounts are hidden.
    static func spoken(_ line: SubcategoryLineModel, month: String, currency: String) -> String {
        if line.kind == .add { return String(localized: "Add a subcategory to \(line.parentName)") }
        let spent = line.spent.map { String(localized: "spent \(spokenMoney($0, currency)) in \(Dates.monthLabel(month))") }
        return [line.name, line.archived ? String(localized: "Archived") : nil, spent, String(localized: "subcategory of \(line.parentName)")]
            .compactMap { $0 }.joined(separator: ", ")
    }
}

/// Which categories' subcategory rows are closed on this device: open by default, kept per budget
/// as a group's fold is. A local preference, never in the budget file.
enum SubcategoryFolds {
    static func key(_ budgetKey: String) -> String { "subcategoryFolds.\(budgetKey)" }

    static func closed(_ budgetKey: String?, in defaults: UserDefaults = .standard) -> Set<String> {
        guard let budgetKey else { return [] }
        return Set(defaults.stringArray(forKey: key(budgetKey)) ?? [])
    }

    static func save(_ closed: Set<String>, _ budgetKey: String?, in defaults: UserDefaults = .standard) {
        guard let budgetKey else { return }
        if closed.isEmpty { defaults.removeObject(forKey: key(budgetKey)) } else { defaults.set(closed.sorted(), forKey: key(budgetKey)) }
    }

    static func toggled(_ closed: Set<String>, _ categoryId: String) -> Set<String> {
        var next = closed
        if next.remove(categoryId) == nil { next.insert(categoryId) }
        return next
    }
}

/// This month's spending by subcategory for the budget's categories that read it: the engine's
/// `subcategoryBreakdown` for the month on every eligible account, the read the category sheet
/// makes (`ReportMath.activitySpendingRequest`), beside the category's Activity.
struct SubcategorySpending: Equatable, Sendable {
    var byCategory: [String: ActivitySpending] = [:]
    /// Categories whose read failed: they show no rows.
    var failed: Set<String> = []

    func read(_ categoryId: String) -> SubcategoryRead {
        if let done = byCategory[categoryId] { return .done(done) }
        return failed.contains(categoryId) ? .failed : .pending
    }
}

/// One read per category, month and revision, reused until the revision changes: opening another
/// category reads only that one.
@MainActor final class SubcategorySpendingReads {
    private var stamp: AnyHashable?
    private var kept: [String: ActivitySpending] = [:]
    private var failed: Set<String> = []

    /// `wanted`'s spending for the snapshot `stamp` names (owner, month, revision), each read once.
    func spending(_ wanted: [String], stamp: AnyHashable, read: (String) async throws -> ActivitySpending) async throws -> SubcategorySpending {
        if stamp != self.stamp {
            self.stamp = stamp
            kept = [:]
            failed = []
        }
        var out = SubcategorySpending()
        for id in wanted {
            if let known = kept[id] {
                out.byCategory[id] = known
                continue
            }
            guard !failed.contains(id) else {
                out.failed.insert(id)
                continue
            }
            do {
                let value = try await read(id)
                try Task.checkCancellation()
                guard stamp == self.stamp else { throw CancellationError() }
                kept[id] = value
                out.byCategory[id] = value
            } catch is CancellationError {
                throw CancellationError()
            } catch {
                if Task.isCancelled { throw CancellationError() }
                // A read that fails shows no rows for that category, never guessed ones.
                failed.insert(id)
                out.failed.insert(id)
            }
        }
        return out
    }
}

/// A subcategory's row in the budget: its name and "Spent $95.00" in secondary style where the
/// category's figures sit (none while the month is read). A tap opens its transactions and a hold
/// its menu: the list's, as a category's are (`BudgetView.openCategory`, `categoryMenu`).
struct SubcategoryLine: View, Equatable {
    var line: SubcategoryLineModel
    /// "Spent $95.00" as the budget writes it (masked while amounts are hidden), or none yet.
    var figure: String?
    /// What VoiceOver reads for the row.
    var spoken: String
    var availableWidth: CGFloat
    @Environment(\.dynamicTypeSize) private var typeSize
    /// One level deeper than a category's name.
    @ScaledMetric(relativeTo: .body) private var indent: CGFloat = 24

    nonisolated static func == (a: SubcategoryLine, b: SubcategoryLine) -> Bool {
        a.line == b.line && a.figure == b.figure && a.spoken == b.spoken && a.availableWidth == b.availableWidth
    }

    var body: some View {
        content
            .padding(.leading, indent)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: spoken))
            .accessibilityAddTraits(.isButton)
            .listRowBackground(Color.cardBackground)
            .listRowInsets(EdgeInsets(top: 6, leading: 16, bottom: 6, trailing: 16))
    }

    @ViewBuilder private var content: some View {
        if line.kind == .add {
            Label { Text(line.name) } icon: { Image(systemName: "plus") }
                .font(.subheadline.weight(.medium))
                .foregroundStyle(Color.urAccent)
                .frame(maxWidth: .infinity, alignment: .leading)
                .frame(minHeight: 28)
        } else {
            // At large text the figure goes under the name, which wraps rather than being cut.
            ViewThatFits(in: .horizontal) {
                if !typeSize.isAccessibilitySize {
                    HStack(spacing: 6) {
                        names.frame(minWidth: 108, idealWidth: 108, maxWidth: .infinity, alignment: .leading)
                        amount.fixedSize()
                    }
                }
                VStack(alignment: .leading, spacing: 2) {
                    names
                    amount.frame(maxWidth: .infinity, alignment: .trailing)
                }
            }
            .frame(minHeight: 28)
        }
    }

    private var names: some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(line.name).font(.subheadline).foregroundStyle(line.kind == .plain ? Color.secondary : Color.primary).lineLimit(3)
            if line.archived { Text("Archived").font(.caption).foregroundStyle(Color.secondary) }
        }
    }

    @ViewBuilder private var amount: some View {
        // At the row's end, where the pill's figure sits: secondary, never a status colour.
        if let figure {
            Text(amounts: figure).font(.sized(14)).monospacedDigit().foregroundStyle(Color.secondary)
                .lineLimit(1).minimumScaleFactor(0.7)
                .padding(.trailing, 10)
        }
    }
}

/// Add subcategory from the budget: a name, and the Subcategories settings' own create action with
/// its rules (an empty name can't be added, a name in use is refused).
struct AddSubcategoryForm: View {
    @Environment(BudgetStore.self) private var store
    var categoryId: String
    /// Told once it's added, so the category opens on it.
    var added: (String) -> Void = { _ in }
    @State private var name = ""
    /// A new one's id, allocated once per name: a retry after a failure is the same subcategory, never a second.
    @State private var pending = (name: "", id: SubcategoryActions.newId())

    var body: some View {
        let trimmed = name.trimmingCharacters(in: .whitespaces)
        let categoryName = store.budget?.row("categories", id: categoryId)?.text("name") ?? ""
        FormSheet(title: String(localized: "Add subcategory"), confirm: String(localized: "Add"), enabled: !trimmed.isEmpty) {
            if pending.name != trimmed { pending = (trimmed, SubcategoryActions.newId()) }
            try await store.committingWorkflow(SubcategoryActions.create(id: pending.id, categoryId: categoryId, name: trimmed))
            store.showToast(SubcategoryActions.added(trimmed, to: categoryName))
            added(categoryId)
        } content: {
            Section {
                TextField("Subcategory name", text: $name).wordsCapitalized()
                    .accessibilityIdentifier("budget-subcategory-new")
            } footer: {
                Text("Every subcategory spends from \(categoryName): its money, target and Available stay the category’s.")
            }
        }
        .sheetDetents([.medium])
    }
}

/// The budget's Rename… for a subcategory row: the Subcategories settings' alert and action.
struct SubcategoryRenameAlert: ViewModifier {
    @Environment(BudgetStore.self) private var store
    @Binding var renaming: Subcategory?
    @State private var text = ""

    func body(content: Content) -> some View {
        content
            .alert("Rename subcategory", isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } })) {
                TextField("Name", text: $text)
                Button("Cancel", role: .cancel) { renaming = nil }
                Button("Save") {
                    guard let s = renaming else { return }
                    renaming = nil
                    guard let action = SubcategoryActions.rename(s, to: text) else { return }
                    let message = SubcategoryActions.renamed(text.trimmingCharacters(in: .whitespaces))
                    SubcategoryActions.run(store, action, message)
                }
                .disabled(text.trimmingCharacters(in: .whitespaces).isEmpty)
            }
            .onChange(of: renaming) { _, s in if let s { text = s.name } }
    }
}

extension SubcategoryActions {
    /// Makes an action from the budget's rows; the engine's refusal (a name already used) shows as
    /// the app's error.
    @MainActor static func run(_ store: BudgetStore, _ action: JSON, _ message: String) {
        Task {
            do {
                try await store.committingWorkflow(action)
                store.showToast(message)
            } catch is ReviewDeclined {
            } catch {
                store.error = error.localizedDescription
            }
        }
    }
}
