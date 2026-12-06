import SwiftUI

/// A category as the Arrange screen moves it.
struct ArrangeCategory: Hashable, Sendable {
    var id: String
    var name: String
}

/// A group as the Arrange screen holds it: its name and its shown categories, in order.
struct ArrangeGroup: Hashable, Sendable {
    var name: String
    var categories: [ArrangeCategory]
}

/// The Categories list's lines: a group's heading, then its categories under it.
enum ArrangeLine: Hashable, Identifiable, Sendable {
    case heading(String)
    case item(ArrangeCategory)

    var id: String {
        switch self {
        case .heading(let name): return "group:\(name)"
        case .item(let category): return "category:\(category.id)"
        }
    }
}

/// What the Arrange screen works out, the same as Android's (ArrangeModel.kt).
enum Arrangement {
    /// The budget's groups in order, each with its shown categories in order, empty groups included,
    /// as the budget lists them. Hidden categories aren't arranged here: they keep their group and place.
    static func of(_ budget: JSON) -> [ArrangeGroup] {
        let shown = orderedGroups(budget) { !$0.flag("hidden") }
        var byGroup: [String: [ArrangeCategory]] = [:]
        for group in shown { byGroup[group.name] = group.categories.map { ArrangeCategory(id: $0.text("id"), name: $0.text("name")) } }
        return groupNames(budget).map { ArrangeGroup(name: $0, categories: byGroup[$0] ?? []) }
    }

    static func lines(_ groups: [ArrangeGroup]) -> [ArrangeLine] {
        groups.flatMap { [ArrangeLine.heading($0.name)] + $0.categories.map(ArrangeLine.item) }
    }

    /// The groups the lines spell out: each category belongs to the heading above it.
    static func groups(_ lines: [ArrangeLine]) -> [ArrangeGroup] {
        var out: [ArrangeGroup] = []
        for line in lines {
            switch line {
            case .heading(let name): out.append(ArrangeGroup(name: name, categories: []))
            case .item(let category): if !out.isEmpty { out[out.count - 1].categories.append(category) }
            }
        }
        return out
    }

    /// The lines after a list's move (rows at `offsets` before `destination`), or nil when it can't be:
    /// only categories move, and never above the first heading, where they'd have no group.
    static func moving(_ lines: [ArrangeLine], from offsets: IndexSet, to destination: Int) -> [ArrangeLine]? {
        guard offsets.allSatisfy({ lines.indices.contains($0) }),
              offsets.allSatisfy({ if case .item = lines[$0] { return true } else { return false } }) else { return nil }
        var moved = lines
        moved.move(fromOffsets: offsets, toOffset: destination)
        guard case .heading = moved.first, moved != lines else { return nil }
        return moved
    }

    /// The categories `ids` taken out of their groups and put at the end of `target`, in the order
    /// they were; a new `target` is added last.
    static func moved(_ groups: [ArrangeGroup], ids: Set<String>, to target: String) -> [ArrangeGroup] {
        let moving = groups.flatMap(\.categories).filter { ids.contains($0.id) }
        var kept = groups.map { ArrangeGroup(name: $0.name, categories: $0.categories.filter { !ids.contains($0.id) }) }
        if !kept.contains(where: { $0.name == target }) { kept.append(ArrangeGroup(name: target, categories: [])) }
        return kept.map { $0.name == target ? ArrangeGroup(name: $0.name, categories: $0.categories + moving) : $0 }
    }

    /// What saves an arrangement: every group in order with its categories in theirs.
    static func action(_ groups: [ArrangeGroup]) -> JSON {
        ["type": "arrangeCategories",
         "groups": .array(groups.map { ["name": .string($0.name), "categories": JSON($0.categories.map(\.id))] })]
    }
}

/// Where the Arrange screen opens: its Categories or its Groups, with one line (by its id) brought into view and marked.
struct ArrangeStart: Hashable {
    enum Tab: Hashable { case categories, groups }
    var tab = Tab.categories
    var focus: String?
}

/// Arranging the budget's categories, in one place: Categories lists every shown category under its
/// group's heading, each with a handle to drag it anywhere, past a heading into another group;
/// tapping categories selects them for Move to group, for a long way or a new group. Groups puts the
/// groups in order, their categories going with them. Nothing changes until Done, which saves the
/// whole arrangement as one change, undone in one step.
struct ArrangeCategoriesView: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    var start: ArrangeStart
    @State private var original: [ArrangeGroup]
    @State private var groups: [ArrangeGroup]
    @State private var tab: ArrangeStart.Tab
    @State private var selected: Set<String> = []
    @State private var focus: String?
    @State private var picking = false
    @State private var addingGroup = false
    @State private var newGroup = ""
    @State private var discarding = false
    @State private var saving = false
    @State private var error: String?

    /// `budget`: the budget as whoever presents the sheet has it. Its groups are listed, on the
    /// tab asked for, from the first frame: filled in as the sheet appeared, it rose on an empty
    /// list and was built again with the rows (and a start on Groups had its mark taken off by
    /// the change of tab).
    init(start: ArrangeStart = ArrangeStart(), budget: JSON?) {
        self.start = start
        let groups = budget.map(Arrangement.of) ?? []
        _original = State(initialValue: groups)
        _groups = State(initialValue: groups)
        _tab = State(initialValue: start.tab)
        _focus = State(initialValue: start.focus)
    }

    private var changed: Bool { groups != original }
    /// The selected categories' ids (the list selects lines by theirs).
    private var selectedIds: Set<String> { Set(selected.compactMap { $0.hasPrefix("category:") ? String($0.dropFirst("category:".count)) : nil }) }

    var body: some View {
        NavigationStack {
            ScrollViewReader { proxy in
                Group {
                    if tab == .categories { categoriesList } else { groupsList }
                }
                .onAppear {
                    guard let focus = start.focus else { return }
                    Task { @MainActor in
                        try? await Task.sleep(for: .milliseconds(250))
                        withAnimation { proxy.scrollTo(focus, anchor: .center) }
                    }
                }
            }
            .safeAreaInset(edge: .top, spacing: 0) {
                VStack(alignment: .leading, spacing: 8) {
                    Picker("Arrange", selection: $tab) {
                        Text("Categories").tag(ArrangeStart.Tab.categories)
                        Text("Groups").tag(ArrangeStart.Tab.groups)
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    Text(tab == .categories ? LocalizedStringKey("Drag ≡ to move a category, even into another group. Tap categories to move several at once.")
                                            : LocalizedStringKey("Drag ≡ to put the groups in order. Their categories go with them."))
                        .font(.footnote).foregroundStyle(Color.secondary)
                    if let error { FormErrorView(message: error) }
                }
                .padding(.horizontal, 16).padding(.vertical, 8)
                .background(Color.groupedBackground)
            }
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if tab == .categories && !selectedIds.isEmpty { selectionBar }
            }
            .onChange(of: tab) { focus = nil }
            .disabled(saving)
            .navigationTitle("Arrange categories")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { if changed { discarding = true } else { dismiss() } }
                }
                ToolbarItem(placement: .confirmationAction) {
                    SaveButton(title: String(localized: "Done"), saving: saving) { save() }
                }
            }
            .confirmationDialog("Discard your changes?", isPresented: $discarding, titleVisibility: .visible) {
                Button("Discard", role: .destructive) { dismiss() }
                Button("Keep editing", role: .cancel) {}
            } message: {
                Text("Your new arrangement isn’t saved.")
            }
            .sheet(isPresented: $picking) {
                let ids = selectedIds
                let one = ids.count == 1 ? groups.flatMap(\.categories).first { ids.contains($0.id) } : nil
                MoveToGroupPicker(title: one.map { String(localized: "Move \($0.name) to") } ?? String(localized: "Move \(ids.count) categories to", locale: .app),
                                  groups: groups.map { ($0.name, $0.categories.count) },
                                  current: one.flatMap { o in groups.first { $0.categories.contains(o) }?.name }) { target in
                    edit(Arrangement.moved(groups, ids: ids, to: target))
                    selected = []
                    picking = false
                }
            }
            .alert("New group", isPresented: $addingGroup) {
                TextField("Group name", text: $newGroup).wordsCapitalized()
                let name = newGroup.trimmingCharacters(in: .whitespaces)
                Button("Add") {
                    if !name.isEmpty && !groups.contains(where: { $0.name == name }) { edit(groups + [ArrangeGroup(name: name, categories: [])]) }
                }
                // Off for no name or a name already taken, as where a category is moved to a new group.
                .disabled(name.isEmpty || groups.contains { $0.name == name })
                Button("Cancel", role: .cancel) {}
            }
        }
        .interactiveDismissDisabled(changed)
    }

    private func edit(_ next: [ArrangeGroup]) {
        groups = next
        focus = nil
    }

    private func save() {
        guard changed else { dismiss(); return }
        let action = Arrangement.action(groups)
        attempt($error, saving: $saving) {
            try await store.committingWorkflow(action)
            store.showToast(String(localized: "Arranged the categories."), undo: true)
            dismiss()
        }
    }

    // MARK: Categories

    private var categoriesList: some View {
        let lines = Arrangement.lines(groups)
        let counts = Dictionary(uniqueKeysWithValues: groups.map { ($0.name, $0.categories.count) })
        return List(selection: $selected) {
            Section {
                ForEach(lines) { line in
                    switch line {
                    case .heading(let name):
                        heading(name, count: counts[name] ?? 0, first: line == lines.first)
                            .moveDisabled(true)
                            .selectionDisabled(true)
                    case .item(let category):
                        Text(category.name).font(.body.weight(.medium)).lineLimit(2)
                            .padding(.vertical, 4)
                            .arrangeCard(marked: focus == line.id || selected.contains(line.id))
                    }
                }
                .onMove { offsets, destination in
                    guard let moved = Arrangement.moving(lines, from: offsets, to: destination) else { return }
                    edit(Arrangement.groups(moved))
                }
                // Last in the section, so the rounding iOS gives a section's last row falls on it and not
                // on a card (the first row is a heading, likewise).
                Text("Hidden categories keep their places.").font(.footnote).foregroundStyle(Color.secondary)
                    .listRowInsets(EdgeInsets(top: 12, leading: 4, bottom: 8, trailing: 4))
                    .listRowBackground(Color.clear)
                    .listRowSeparator(.hidden)
                    .selectionDisabled(true)
            }
        }
        .arrangeList()
    }

    /// A group's name over its categories, with how many it has; an empty one says where to drop one.
    private func heading(_ name: String, count: Int, first: Bool) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack {
                Text(name).font(.headline).lineLimit(2)
                Spacer()
                if count > 0 { Text(count, format: .number).font(.footnote).monospacedDigit().foregroundStyle(Color.secondary) }
            }
            if count == 0 {
                Text("No categories yet. Drag one here.").font(.footnote).foregroundStyle(Color.secondary)
            }
        }
        // On the page, not a card, in line with the cards' edge, as Android's headings are.
        .listRowInsets(EdgeInsets(top: first ? 2 : 16, leading: 4, bottom: 4, trailing: 4))
        .listRowBackground(Color.clear)
        .listRowSeparator(.hidden)
        .accessibilityAddTraits(.isHeader)
    }

    private var selectionBar: some View {
        HStack(spacing: 12) {
            Text("\(selectedIds.count) selected").font(.subheadline.weight(.semibold))
            Spacer()
            Button("Clear") { selected = [] }
            Button { picking = true } label: { Label("Move to group…", systemImage: "folder") }
                .buttonStyle(.borderedProminent)
        }
        .padding(.horizontal, 16).padding(.vertical, 10)
        .background(.bar)
        .overlay(alignment: .top) { Hairline() }
    }

    // MARK: Groups

    private var groupsList: some View {
        List {
            Section {
                // Nothing to see: the section's first row, so the rounding iOS gives that row falls on
                // it and not on the first card (New group is the last row, likewise).
                Color.clear.frame(height: 0)
                    .listRowInsets(EdgeInsets())
                    .listRowBackground(Color.clear)
                    .listRowSeparator(.hidden)
                    .accessibilityHidden(true)
                ForEach(groups, id: \.name) { group in
                    VStack(alignment: .leading, spacing: 2) {
                        Text(group.name).font(.body.weight(.medium)).lineLimit(2)
                        Text(group.categories.isEmpty ? String(localized: "No categories") : String(localized: "\(group.categories.count) categories", locale: .app))
                            .font(.footnote).foregroundStyle(Color.secondary)
                    }
                    .padding(.vertical, 2)
                    .id("group:\(group.name)")
                    .arrangeCard(marked: focus == "group:\(group.name)")
                }
                .onMove { offsets, destination in
                    var next = groups
                    next.move(fromOffsets: offsets, toOffset: destination)
                    edit(next)
                }
                Button { newGroup = ""; addingGroup = true } label: { Label("New group", systemImage: "folder.badge.plus").fontWeight(.semibold) }
                    .padding(.top, 10)
                    .listRowBackground(Color.clear)
                    .listRowSeparator(.hidden)
            }
        }
        .arrangeList()
    }
}

private extension View {
    /// The Arrange lists' page, as Android's: each line a card of its own (`arrangeCard`), headings
    /// on the page between them. iOS's grouped list sets the margins and the drag handles; it rounds
    /// a section's first and last rows itself, more widely, so neither of those is ever a card.
    func arrangeList() -> some View {
        groupedList()
            .appGround()
            // A heading only as tall as its words, close over its first card.
            .environment(\.defaultMinListRowHeight, 0)
            .reorderMode(true)
    }

    /// A line to arrange as a card of its own, a little apart from the next with no rule between,
    /// as Android draws them; tinted while it's selected or brought into view.
    func arrangeCard(marked: Bool) -> some View {
        listRowBackground(RoundedRectangle(cornerRadius: 14, style: .continuous)
            .fill(marked ? Color.urAccent.opacity(0.12) : Color.cardBackground)
            .padding(.vertical, 3))
        .listRowSeparator(.hidden)
    }
}

/// Where to move one or more categories: the groups, the one they're in checked, and New group.
/// A category's own Move to group also offers the whole arrangement, with `arrange`.
struct MoveToGroupPicker: View {
    @Environment(\.dismiss) private var dismiss
    var title: String
    var groups: [(name: String, count: Int)]
    var current: String?
    var arrange: (() -> Void)? = nil
    var pick: (String) -> Void
    @State private var naming = false
    @State private var name = ""

    var body: some View {
        let trimmed = name.trimmingCharacters(in: .whitespaces)
        let taken = groups.contains { $0.name == trimmed }
        NavigationStack {
            AppList {
                Section {
                    ForEach(groups, id: \.name) { group in
                        Button {
                            if group.name == current { dismiss() } else { pick(group.name) }
                        } label: {
                            HStack {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(group.name).foregroundStyle(Color.primary)
                                    Text(group.count == 0 ? String(localized: "No categories") : String(localized: "\(group.count) categories", locale: .app))
                                        .font(.footnote).foregroundStyle(Color.secondary)
                                }
                                Spacer()
                                if group.name == current {
                                    Image(systemName: "checkmark").foregroundStyle(Color.urAccent).accessibilityLabel("Current group")
                                }
                            }
                            .contentShape(Rectangle())
                        }
                    }
                }
                Section {
                    Button { name = ""; naming = true } label: { Label("New group…", systemImage: "folder.badge.plus") }
                }
                if let arrange {
                    Section {
                        Button(action: arrange) { Label("Arrange all categories", systemImage: "arrow.up.arrow.down") }
                    }
                }
            }
            .groupedList()
            .navigationTitle(title)
            .inlineTitle()
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
            .alert("New group", isPresented: $naming) {
                TextField("Group name", text: $name).wordsCapitalized()
                // The name as typed when Add is tapped: an alert keeps the action it was last given,
                // which can be from the first letter typed, so `trimmed` here would cut the name short.
                Button("Add") {
                    let typed = name.trimmingCharacters(in: .whitespaces)
                    if !typed.isEmpty { pick(typed) }
                }.disabled(trimmed.isEmpty || taken)
                Button("Cancel", role: .cancel) {}
            } message: {
                if taken { Text("There is already a group called \(trimmed).") }
            }
        }
        .sheetDetents([.medium, .large])
    }
}
