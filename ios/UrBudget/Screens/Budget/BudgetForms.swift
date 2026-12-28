import SwiftUI

/// A small form in a sheet, with Cancel and its action in the navigation bar.
struct FormSheet<Content: View>: View {
    @Environment(\.dismiss) private var dismiss
    var title: String
    var confirm = String(localized: "Save")
    var enabled = true
    var destructive = false
    /// What's typed in it, asked about before it closes (`FormEdits`); a form with nothing to
    /// type (a choice to confirm) has none.
    var edits: FormEdits?
    /// Runs the change and waits for it to save; the sheet closes only when it has.
    var onConfirm: () async throws -> Void
    @ViewBuilder var content: Content
    /// The form's tour, from a ? in its bar (`GuideFormHelpButton`); no ? without one.
    var help: (() -> Void)?
    @State private var none = FormEdits()
    @State private var error: String?
    @State private var saving = false

    var body: some View {
        NavigationStack {
            ScrollViewReader { proxy in
                CompactForm {
                    content
                    if let error { FormErrorView(message: error) }
                }
                .scrollsToGuideField(proxy)
            }
            .lockedWhileSaving(saving)
            .navigationTitle(title)
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { CancelButton(edits: edits ?? none, saving: saving) { dismiss() } }
                if let help {
                    ToolbarItem(placement: .trailingBar) { GuideFormHelpButton(action: help).lockedWhileSaving(saving) }
                }
                ToolbarItem(placement: .confirmationAction) {
                    SlowSpinner(busy: saving) {
                        Button(confirm, role: destructive ? .destructive : nil) {
                            guard !saving else { return }
                            saving = true
                            error = nil
                            Task {
                                do {
                                    try await onConfirm()
                                    dismiss()
                                } catch {
                                    self.error = error.localizedDescription
                                }
                                saving = false
                            }
                        }
                        .fontWeight(.semibold)
                        .disabled(!enabled)
                    }
                }
            }
        }
        .asksBeforeDiscarding(edits ?? none, saving: saving)
    }
}

struct NewCategoryForm: View {
    @Environment(BudgetStore.self) private var store
    var presetGroup: String?
    var presetName = ""
    /// Called with the new category's id once it's saved, as a picker that offered to create it chooses it.
    var onCreated: ((String) -> Void)?
    @State private var name: String
    @State private var group: String
    @State private var newGroup = false
    @State private var started: Bool
    @State private var edits = FormEdits()

    /// A budget's first group is named in the app's language, as the engine names its own.
    private static var firstGroup: String { String(localized: "Everyday", comment: "The group of a budget's first category.") }

    /// `groups`: the groups a category can go in (`spendingGroupNames`), as whoever presents the
    /// form has them. With them, or a group asked for, the form opens with its name and group in
    /// place; filled in as it appeared, it was built twice over. Without either, the group is
    /// still chosen as the form appears.
    init(presetGroup: String? = nil, presetName: String = "", groups: [String]? = nil, onCreated: ((String) -> Void)? = nil) {
        self.presetGroup = presetGroup
        self.presetName = presetName
        self.onCreated = onCreated
        var group = presetGroup
        if group == nil, let groups { group = groups.first ?? Self.firstGroup }
        _name = State(initialValue: presetName)
        _group = State(initialValue: group ?? "")
        _started = State(initialValue: group != nil)
    }

    var body: some View {
        let existing = store.budget.map { spendingGroupNames($0, keeping: presetGroup) } ?? []
        FormSheet(title: String(localized: "New category"), confirm: String(localized: "Add"),
                  enabled: !name.trimmingCharacters(in: .whitespaces).isEmpty && !group.trimmingCharacters(in: .whitespaces).isEmpty, edits: edits) {
            let id = try await store.saveCategory(name: name, group: group)
            onCreated?(id)
        } content: {
            TextField("Category name", text: $name).wordsCapitalized()
            if newGroup || existing.isEmpty {
                TextField("New group name", text: $group).wordsCapitalized()
            } else {
                Picker("Group", selection: $group) {
                    ForEach(existing, id: \.self) { Text($0).tag($0) }
                    Text("New group…").tag("__new")
                }
                .onChange(of: group) { _, value in if value == "__new" { newGroup = true; group = "" } }
            }
        }
        .sheetDetents([.medium])
        .onAppear {
            // Only where the form was opened without its groups (`init`).
            guard !started else { return }
            started = true
            group = existing.first ?? Self.firstGroup
        }
        .retainingEditorDraft("NewCategoryForm", values: ["name": .string(name), "group": .string(group)], edits: edits, ready: started)
    }
}

/// A new, empty group: it waits in the group order with an "Add a category" row.
struct NewGroupForm: View {
    @Environment(BudgetStore.self) private var store
    @State private var name = ""
    @State private var edits = FormEdits()

    var body: some View {
        let existing = store.budget.map(groupNames) ?? []
        let trimmed = name.trimmingCharacters(in: .whitespaces)
        let taken = existing.contains(trimmed)
        FormSheet(title: String(localized: "New category group"), confirm: String(localized: "Add"), enabled: !trimmed.isEmpty && !taken, edits: edits) {
            try await store.committingWorkflow(["type": "addGroup", "name": .string(trimmed)])
        } content: {
            TextField("Group name", text: $name).wordsCapitalized()
            if taken { FormErrorView(message: String(localized: "There is already a group called \(trimmed).")) }
        }
        .sheetDetents([.medium])
        .retainingEditorDraft("NewGroupForm", values: ["name": .string(name)], edits: edits)
    }
}

struct RenameGroupForm: View {
    @Environment(BudgetStore.self) private var store
    var group: String
    @State private var name: String
    @State private var edits = FormEdits()

    init(group: String) {
        self.group = group
        _name = State(initialValue: group)
    }

    var body: some View {
        let existing = store.budget.map(groupNames) ?? []
        let trimmed = name.trimmingCharacters(in: .whitespaces)
        FormSheet(title: String(localized: "Rename group"), enabled: !trimmed.isEmpty && trimmed != group, edits: edits) {
            try await store.committingWorkflow(["type": "renameGroup", "from": .string(group), "to": .string(trimmed)])
            if existing.contains(trimmed) { store.showToast(String(localized: "Merged \(group) into \(trimmed)."), undo: true) }
        } content: {
            Section {
                TextField("Group name", text: $name).wordsCapitalized()
            } footer: {
                Text("An existing group's name merges the two groups.")
            }
        }
        .sheetDetents([.medium])
        .retainingEditorDraft("RenameGroupForm", values: ["group": .string(group), "name": .string(name)], edits: edits)
    }
}

/// Deleting a group moves its categories to another group (a merge), or drops an empty group from the order.
struct DeleteGroupForm: View {
    @Environment(BudgetStore.self) private var store
    var group: String
    @State private var target = ""

    var body: some View {
        let others = (store.budget.map(groupNames) ?? []).filter { $0 != group }
        // Hidden categories count too: they'd be left in a group that no longer shows.
        let members = (store.budget?.rows("categories") ?? []).filter { $0.text("group") == group }
        let count = members.count
        let hidden = members.count { $0.flag("hidden") }
        FormSheet(title: String(localized: "Delete \(group)"), confirm: String(localized: "Delete"), enabled: count == 0 || !target.isEmpty, destructive: true) {
            // Its categories, hidden ones too, move first.
            var action: JSON = ["type": "deleteGroup", "name": .string(group)]
            if count > 0 { action["moveTo"] = .string(target) }
            try await store.committingWorkflow(action)
            store.showToast(count == 0 ? String(localized: "Deleted \(group).") : String(localized: "Deleted \(group). Its categories moved to \(target)."), undo: true)
        } content: {
            if count == 0 {
                Text("The group is empty.").foregroundStyle(Color.secondary)
            } else if others.isEmpty {
                Text("This is the only group. Add another group to move its categories to first.").foregroundStyle(Color.secondary)
            } else {
                Section {
                    Picker(selection: $target) {
                        ForEach(others, id: \.self) { Text($0).tag($0) }
                    } label: {
                        Text("Move its \(count) categories to")
                    }
                } footer: {
                    if hidden > 0 { Text("Including \(hidden) hidden categories.") }
                }
            }
        }
        .sheetDetents([.medium])
        .onAppear { if target.isEmpty { target = others.first ?? "" } }
        .retainingEditorDraft("DeleteGroupForm", values: ["group": .string(group), "target": .string(target)])
    }
}

/// The month's note and the income you expect, for comparing with targets.
struct BudgetPlanningForm: View {
    @Environment(BudgetStore.self) private var store
    var month: String
    @State private var note = ""
    @State private var income = ""
    @State private var started = false
    @State private var edits = FormEdits()

    var body: some View {
        FormSheet(title: Dates.monthLabel(month), edits: edits) {
            let expected: Int64? = income.trimmingCharacters(in: .whitespaces).isEmpty ? nil : try Money.parse(income)
            if let expected, expected < 0 { throw AppError(String(localized: "Expected income must be zero or positive.")) }
            try await store.committingWorkflow(["type": "setBudgetPlanning", "month": .string(month), "note": .string(note),
                            "expectedIncome": expected.map(JSON.int) ?? .null])
        } content: {
            Section("Month note") {
                TextField("Note", text: $note, axis: .vertical).lineLimit(4...10)
            }
            Section {
                AmountField(title: String(localized: "Expected monthly income (\(store.currency))"), text: $income)
            } footer: {
                Text("Expected income helps compare your targets with your plan. It doesn’t add money to Unassigned.")
            }
        }
        .onAppear {
            guard !started, let budget = store.budget else { return }
            started = true
            note = budget.rows("ynabMonths").first { $0.text("month").hasPrefix(month) }?.text("note") ?? ""
            income = budget["expectedIncome"].isNull ? "" : Money.editable(budget.long("expectedIncome"))
        }
        .retainingEditorDraft("BudgetPlanningForm", values: ["month": .string(month), "note": .string(note), "income": .string(income)], edits: edits, ready: started)
    }
}

/// Moves a category to another group (or a new one), at the end of it, as soon as one is picked;
/// `arrange` opens the whole arrangement instead, for anything finer.
struct MoveToGroupForm: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var categoryId: String
    var arrange: (() -> Void)?

    var body: some View {
        let budget = store.budget ?? [:]
        let current = budget.row("categories", id: categoryId)
        let name = current?.text("name") ?? ""
        let shown = Dictionary(grouping: budget.rows("categories").filter { !$0.flag("hidden") }) { $0.text("group", "Everyday") }
        MoveToGroupPicker(title: String(localized: "Move \(name) to"), groups: groupNames(budget).map { ($0, shown[$0]?.count ?? 0) },
                          current: current?.text("group"), arrange: arrange) { target in
            store.workflow(["type": "organizeCategory", "id": .string(categoryId), "group": .string(target), "beforeId": .null]) {
                store.showToast(String(localized: "Moved \(name) to \(target)."), undo: true)
            }
            dismiss()
        }
    }
}


/// Ordered durable raw fields. A forced budget switch leaves the former editor recoverable.
@MainActor
final class EditorDraftCheckpoint {
    let id = UUID().uuidString
    private let identity: String
    private let target: String
    private let baseline: JSON
    private weak var store: BudgetStore?
    private var budgetID: String?
    private var epoch: Int64 = 0
    private var previous: JSON?
    private var checkpointFailed = false
    private var tail: Task<Void, Never>?

    init?(store: BudgetStore, target: String, baseline: JSON) {
        // SwiftUI can mount an outgoing form again as a sync pass closes a budget.
        // Such a form has no draft of its own and must not bind to the next budget.
        guard let identity = store.identity, !identity.isEmpty, !store.viewOnly else { return nil }
        self.store = store; self.identity = identity; self.target = target; self.baseline = baseline
        self.budgetID = store.openAccess?.id
    }
    private func owner() async throws -> String {
        if let budgetID { return budgetID }
        let library = try await Task.detached { try NativeCore.service("library_snapshot") }.value
        guard let row = library.rows("entries").first(where: { $0.text("path") == identity }) else {
            throw AppError(String(localized: "The editor's budget is no longer in the library."))
        }
        budgetID = row.text("id")
        return row.text("id")
    }
    func save(_ values: JSON) {
        guard previous != values else { return }
        previous = values
        epoch += 1
        let next = epoch, before = tail
        tail = Task {
            await before?.value
            guard next == epoch else { return }
            do {
                let params: JSON = ["budgetId": .string(try await owner()), "id": .string(id), "epoch": .string(String(next)),
                                    "target": .string(target), "baseline": baseline, "values": values]
                _ = try await Task.detached { try NativeCore.service("editor_checkpoint", params) }.value
                checkpointFailed = false
            } catch { checkpointFailed = true; store?.error = error.localizedDescription }
        }
    }
    func discard(onlyIfActive: Bool = false) {
        guard epoch > 0 else { return }
        let savedEpoch = epoch, before = tail
        tail = Task {
            await before?.value
            // The save resolves the budget before it writes. If that never happened
            // there is nothing to discard, even if another budget has since opened.
            guard let budget = budgetID, !onlyIfActive || !checkpointFailed else { return }
            do {
                let params: JSON = ["budgetId": .string(budget), "id": .string(id), "epoch": .string(String(savedEpoch)), "onlyIfActive": .bool(onlyIfActive)]
                _ = try await Task.detached { try NativeCore.service("editor_discard", params) }.value
            } catch { store?.error = error.localizedDescription }
        }
    }
}


private struct RetainedEditorDraft: ViewModifier {
    @Environment(BudgetStore.self) private var store
    var target: String
    var values: JSON
    var enabled: Bool
    @State private var checkpoint: EditorDraftCheckpoint?
    @State private var identity: String?
    func body(content: Content) -> some View {
        content.onAppear {
            guard enabled, store.identity != nil else { return }
            if checkpoint == nil {
                identity = store.identity
                checkpoint = EditorDraftCheckpoint(store: store, target: target, baseline: editorBaseline(store.budget ?? [:], values: values, version: store.version))
            }
            checkpoint?.save(values)
        }
        .onChange(of: enabled) { _, active in
            if active, store.identity != nil {
                identity = store.identity
                checkpoint = EditorDraftCheckpoint(store: store, target: target, baseline: editorBaseline(store.budget ?? [:], values: values, version: store.version))
                checkpoint?.save(values)
            } else {
                let closing = checkpoint, owner = identity
                checkpoint = nil
                store.afterPending { if owner == store.identity && store.error == nil { closing?.discard(onlyIfActive: true) } }
            }
        }
        .onChange(of: values) { _, next in if enabled { checkpoint?.save(next) } }
        .onDisappear {
            let closing = checkpoint, owner = identity
            store.afterPending { if owner == store.identity && store.error == nil { closing?.discard(onlyIfActive: true) } }
        }
    }
}
extension View {
    /// `edits`: the form's, when what it asks about before it closes is what its draft holds; `ready`
    /// once the form is filled in with what's saved.
    func retainingEditorDraft(_ target: String, values: JSON, enabled: Bool = true, edits: FormEdits? = nil, ready: Bool = true) -> some View {
        modifier(RetainedEditorDraft(target: target, values: values, enabled: enabled)).notingEdits(edits, values, ready: enabled && ready)
    }

    /// The same for a form whose amount is on the keypad: its text is kept under `amount`, with
    /// the form's other `values`. The keypad's text changes with every key, and a form that read
    /// it for its draft was worked out again, whole, at each one. Here only the draft reads it.
    func retainingEditorDraft(_ target: String, values: JSON, amount: String, on pad: PadState, enabled: Bool = true,
                              edits: FormEdits? = nil, ready: Bool = true) -> some View {
        background { KeypadDraft(target: target, values: values, amount: amount, pad: pad, enabled: enabled, edits: edits, ready: ready) }
    }
}

/// A draft's fields with the keypad's text among them, under `key`.
func draftValues(_ values: JSON, amount key: String, _ text: String) -> JSON {
    var all = values
    all[key] = .string(text)
    return all
}

/// A form's draft with the keypad's amount in it, kept from behind the form: the one view that
/// reads the keypad's text as it's typed, so a key draws this again and not the form. Nothing
/// shows; it's there with the form, and goes with it.
private struct KeypadDraft: View {
    var target: String
    var values: JSON
    var amount: String
    var pad: PadState
    var enabled: Bool
    var edits: FormEdits?
    var ready: Bool

    var body: some View {
        Color.clear.retainingEditorDraft(target, values: draftValues(values, amount: amount, pad.text), enabled: enabled, edits: edits, ready: ready)
    }
}

/// Opening records needed to review a draft; large history remains in the retained budget database.
private func editorBaseline(_ budget: JSON, values: JSON, version: Int) -> JSON {
    var references = Set<String>()
    func collect(_ value: JSON) {
        switch value {
        case .string(let text): if !text.isEmpty { references.insert(text) }
        case .array(let rows): rows.forEach(collect)
        case .object(let fields): fields.values.forEach(collect)
        default: break
        }
    }
    collect(values)
    var result: JSON = ["name": budget["name"], "currency": budget["currency"], "version": .string(String(version))]
    for table in ["accounts", "categories", "loans", "schedules", "payees", "payeeRules", "ynabMonths", "assignments"] {
        result[table] = .array(budget.rows(table).filter { row in
            (table == "schedules" ? ["id"] : ["id", "accountId", "categoryId", "name", "month"]).contains { references.contains(row.text($0)) }
        })
    }
    return result
}
