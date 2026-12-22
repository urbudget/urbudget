import SwiftUI

/// The register's saved views (SavedViews): what the filter menu lists and the alerts it opens.
@MainActor @Observable final class SavedViewsModel {
    enum Naming { case save, rename }
    struct Repair: Identifiable {
        var view: SavedViews.View
        var problems: [SavedViews.Problem]
        var id: String { view.id }
    }

    /// The open budget's list for the signed-in profile; nil while the profile isn't known.
    private(set) var scope: SavedViews.Scope?
    private(set) var views: [SavedViews.View] = []
    private(set) var writable = true
    /// The view the register was last opened on.
    var current: String?
    var naming: Naming?
    var name = ""
    var deleting: SavedViews.View?
    var repairing: Repair?
    @ObservationIgnored let defaults: UserDefaults

    init(current: String? = nil, defaults: UserDefaults = .standard) {
        self.current = current
        self.defaults = defaults
    }

    var open: SavedViews.View? { views.first { $0.id == current } }

    func use(_ scope: SavedViews.Scope?) {
        // Another budget or profile: its own list, and no view of the last one open.
        if scope != self.scope, self.scope != nil { current = nil }
        self.scope = scope
        reload()
    }
    func reload() {
        views = scope.map { SavedViews.load(defaults, $0) } ?? []
        writable = scope.map { SavedViews.writable(defaults, $0) } ?? false
    }

    /// Search's repair (Request 57): that view's Repair alert, or with no id the first view this
    /// build can repair. False when there's none to repair.
    @discardableResult
    func askToRepair(_ id: String) -> Bool {
        let found = SavedViews.problems(views.filter { id.isEmpty || $0.id == id })
        for view in views where id.isEmpty || view.id == id {
            let problems = found[view.id] ?? []
            guard id.isEmpty ? SearchClientSourcesReader.repairable(problems) : !problems.isEmpty else { continue }
            repairing = Repair(view: view, problems: problems)
            return true
        }
        return false
    }
}

/// The Saved views submenu of the register's filter menu: the budget's views, then Save view and, for
/// the one open, Update, Rename and Delete.
struct SavedViewsMenu: View {
    let model: SavedViewsModel
    let budget: JSON
    let state: SavedViews.State
    /// False while the register shows what a view can't keep (an amount that doesn't read).
    let savable: Bool
    let apply: (String, SavedViews.State) -> Void

    var body: some View {
        if model.scope != nil {
            Menu {
                ForEach(model.views) { view in
                    Button { choose(view) } label: {
                        if view.id == model.current { Label(view.name, systemImage: "checkmark") } else { Text(view.name) }
                    }
                }
                if !model.views.isEmpty { Divider() }
                Button { model.name = ""; model.naming = .save } label: { Label("Save view…", systemImage: "bookmark") }
                    .disabled(!model.writable || !savable)
                if let open = model.open {
                    Button("Update “\(open.name)”") {
                        if let scope = model.scope { SavedViews.update(model.defaults, scope, id: open.id, state) }
                        model.reload()
                    }
                    .disabled(!model.writable || !savable || SavedViews.shows(open, state))
                    Button("Rename “\(open.name)”…") { model.name = open.name; model.naming = .rename }
                        .disabled(!model.writable)
                    Button("Delete “\(open.name)”", role: .destructive) { model.deleting = open }
                        .disabled(!model.writable)
                }
            } label: {
                // "Saved views", as search names them.
                Label(model.open?.name ?? String(localized: "Saved views"), systemImage: model.open == nil ? "bookmark" : "bookmark.fill")
            }
        }
    }

    private func choose(_ view: SavedViews.View) {
        let problems = SavedViews.problems(view)
        if problems.isEmpty {
            model.current = view.id
            apply(view.id, SavedViews.state(of: view))
        } else {
            model.repairing = .init(view: view, problems: problems)
        }
    }
}

extension View {
    /// The alerts the Views menu opens: a view's name, deleting one, and repairing one that can't open as saved.
    func savedViewsAlerts(_ model: SavedViewsModel, budget: JSON, state: SavedViews.State, apply: @escaping (String, SavedViews.State) -> Void) -> some View {
        modifier(SavedViewsAlerts(model: model, budget: budget, state: state, apply: apply))
    }
}

private struct SavedViewsAlerts: ViewModifier {
    @Bindable var model: SavedViewsModel
    let budget: JSON
    let state: SavedViews.State
    let apply: (String, SavedViews.State) -> Void

    func body(content: Content) -> some View {
        content
            .alert(model.naming == .rename ? "Rename view" : "Save view",
                   isPresented: Binding(get: { model.naming != nil }, set: { if !$0 { model.naming = nil } })) {
                TextField("View name", text: $model.name)
                Button("Cancel", role: .cancel) { model.naming = nil }
                Button(model.naming == .rename ? "Rename" : "Save") { name() }
                    .disabled(model.name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
            .confirmationDialog(Text("Delete the view “\(model.deleting?.name ?? "")”?"),
                                isPresented: Binding(get: { model.deleting != nil }, set: { if !$0 { model.deleting = nil } }),
                                titleVisibility: .visible, presenting: model.deleting) { view in
                Button("Delete", role: .destructive) { delete(view) }
            } message: { _ in
                Text("Only the view goes. The budget and its transactions stay as they are.")
            }
            .alert(Text("Repair “\(model.repairing?.view.name ?? "")”"),
                   isPresented: Binding(get: { model.repairing != nil }, set: { if !$0 { model.repairing = nil } }),
                   presenting: model.repairing) { repair in
                Button("Remove them and open") { open(repair) }
                    // Repair only what this build understands, in the schema it reads (Request 57).
                    .disabled(!model.writable || repair.view.schema != SavedViews.schema
                              || repair.problems.contains(.unreadable) && repair.view.schema == 2 || repair.problems.contains(.newer))
                Button("Delete view", role: .destructive) { delete(repair.view) }
                Button("Cancel", role: .cancel) { model.repairing = nil }
            } message: { repair in
                Text((repair.problems.map(Self.words) + [String(localized: "Opening it without them would list more transactions than the view did.")]).joined(separator: "\n"))
            }
    }

    private static func words(_ problem: SavedViews.Problem) -> String {
        switch problem {
        case .account: String(localized: "An account it uses was deleted or merged.")
        case .category: String(localized: "A category it uses was deleted or merged.")
        case .subcategory: String(localized: "A subcategory it uses is gone.")
        case .unreadable: String(localized: "It has a filter this version of UrBudget can’t use.")
        case .newer: String(localized: "A newer version of UrBudget saved this view. Update UrBudget on this device to open it.")
        }
    }

    private func name() {
        guard let scope = model.scope else { return }
        let name = String(model.name.trimmingCharacters(in: .whitespacesAndNewlines).prefix(80))
        if model.naming == .rename, let open = model.open { SavedViews.rename(model.defaults, scope, id: open.id, to: name) }
        else { model.current = SavedViews.save(model.defaults, scope, name: name, state).id }
        model.naming = nil
        model.reload()
    }

    private func delete(_ view: SavedViews.View) {
        guard let scope = model.scope else { return }
        SavedViews.delete(model.defaults, scope, id: view.id)
        if model.current == view.id { model.current = nil }
        model.deleting = nil
        model.repairing = nil
        model.reload()
    }

    private func open(_ repair: SavedViewsModel.Repair) {
        guard let scope = model.scope else { return }
        let repaired = SavedViews.withoutProblems(repair.view, repair.problems, in: budget)
        SavedViews.replace(model.defaults, scope, with: repaired)
        model.repairing = nil
        model.reload()
        model.current = repaired.id
        apply(repaired.id, SavedViews.state(of: repaired))
    }
}
