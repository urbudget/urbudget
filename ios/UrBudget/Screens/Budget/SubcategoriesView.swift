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
                            Text(active.map(index.displayName).formatted(.list(type: .and))).font(.footnote).foregroundStyle(Color.secondary).lineLimit(2)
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

    private static func newId() -> String { "sc-\(UUID().uuidString.lowercased())" }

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
                    Button("Add", action: add).disabled(name.trimmingCharacters(in: .whitespaces).isEmpty || saving)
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
                guard !trimmed.isEmpty, trimmed != s.name else { return }
                run(["type": "renameSubcategory", "id": .string(s.id), "name": .string(trimmed)], String(localized: "Renamed to \(trimmed)."))
            }
        }
    }

    private func add() {
        let trimmed = name.trimmingCharacters(in: .whitespaces)
        guard !trimmed.isEmpty else { return }
        if pending.name != trimmed { pending = (trimmed, Self.newId()) }
        let categoryName = store.budget?.row("categories", id: categoryId)?.text("name") ?? ""
        run(["type": "createSubcategory", "id": .string(pending.id), "categoryId": .string(categoryId), "name": .string(trimmed)],
            String(localized: "Added \(trimmed) to \(categoryName).")) {
            name = ""
            pending = ("", Self.newId())
        }
    }

    private func setArchived(_ s: Subcategory, _ archived: Bool) {
        run(["type": "setSubcategoryArchived", "id": .string(s.id), "archived": .bool(archived)],
            archived ? String(localized: "Archived \(s.name).") : String(localized: "Restored \(s.name)."))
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
