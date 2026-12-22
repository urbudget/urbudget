import SwiftUI

/// A set of categories a new budget can start with, as the engine writes them in the language in
/// use (budget_templates.rs): the same list on desktop and Android. Its names are the new budget's
/// own afterwards, to rename or delete like any other.
struct BudgetTemplate: Identifiable, Equatable {
    var id: String
    var name: String
    var description: String
    /// The groups and how many categories, or the description when there are none.
    var summary: String
    /// Its categories in order, each with its place ("<group>.<category>" from 0), which the setup
    /// walkthrough's answers name them by.
    var places: [SetupCategory] = []
    var hasCategories: Bool { !places.isEmpty }

    /// The one a new budget starts on, the engine's first.
    static let defaultID = "everyday"

    /// Every template, in the order the engine lists them; none if it can't say.
    static func all() -> [BudgetTemplate] {
        guard let reply = try? NativeCore.engine("budgetTemplates") else { return [] }
        return reply["templates"].array.map {
            BudgetTemplate(id: $0.text("id"), name: $0.text("name"), description: $0.text("description"),
                           summary: $0.text("summary"), places: $0.rows("groups").enumerated().flatMap { g, group in
                group["categories"].array.enumerated().map { c, name in
                    SetupCategory(id: "\(g).\(c)", name: name.string, group: group.text("name"))
                }
            })
        }
    }
}

/// Which template a new budget starts with: one row showing the chosen one and what it holds,
/// opening the list to choose another.
struct TemplatePicker: View {
    @Binding var selection: String
    @Environment(BudgetStore.self) private var store
    @State private var templates: [BudgetTemplate] = []

    var body: some View {
        let chosen = templates.first { $0.id == selection }
        NavigationLink {
            TemplateList(templates: templates, selection: $selection)
        } label: {
            VStack(alignment: .leading, spacing: 2) {
                LabeledContent("Categories") { Text(verbatim: chosen?.name ?? "") }
                if let chosen {
                    Text(verbatim: chosen.summary).font(.footnote).foregroundStyle(Color.secondary)
                }
            }
        }
        .disabled(templates.isEmpty)
        // Asked once the store has started, which is when the engine learns the app's language: the
        // welcome screen debug builds open over the app (`-open welcome`) appears before that.
        .task(id: store.loading) { if !store.loading { templates = BudgetTemplate.all() } }
    }
}

/// The templates with what each is for, the chosen one ticked. Choosing one goes back. On the app's
/// page and cards, as the currency list beside it (navy in dark, not iOS's grey).
private struct TemplateList: View {
    var templates: [BudgetTemplate]
    @Binding var selection: String
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        AppList(templates, id: \.id) { template in
            Button {
                selection = template.id
                dismiss()
            } label: {
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(verbatim: template.name).foregroundStyle(Color.primary)
                        Text(verbatim: template.description).font(.footnote).foregroundStyle(Color.secondary)
                        if template.hasCategories {
                            Text(verbatim: template.summary).font(.footnote).foregroundStyle(Color.secondary)
                        }
                    }
                    Spacer(minLength: 0)
                    if template.id == selection {
                        Image(systemName: "checkmark").fontWeight(.semibold).foregroundStyle(Color.urAccent)
                    }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityAddTraits(template.id == selection ? .isSelected : [])
        }
        .groupedList()
        .navigationTitle("Categories")
        .inlineTitle()
    }
}

/// How a new budget starts, as the desktop's welcome sets one up (newBudget.ts, Welcome.tsx).
enum StarterBudget {
    /// The device's way of writing numbers and dates, as a new budget's starting formats.
    static func localFormats(currency: String, locale: Locale = .current) -> (number: LibraryNumberFormat, date: String) {
        let decimal = locale.decimalSeparator == "," ? "," : "."
        // Spaces of any width group as a space; a typographic apostrophe as an apostrophe.
        let separators: [String: String] = [",": ",", ".": ".", " ": " ", "\u{00A0}": " ", "\u{202F}": " ", "'": "'", "\u{2019}": "'"]
        var group = separators[locale.groupingSeparator ?? ","] ?? ","
        if group == decimal { group = decimal == "." ? "," : "." }
        let pattern = DateFormatter.dateFormat(fromTemplate: "yMd", options: 0, locale: locale) ?? ""
        let date = pattern.hasPrefix("M") ? "mdy" : pattern.hasPrefix("d") ? "dmy" : "iso"
        return (LibraryNumberFormat(decimal: decimal, group: group, symbol: LibraryNumberFormat.defaultSymbol(currency)), date)
    }

    /// Whether a budget is a sample to try things on. Samples made before they were marked are known
    /// by the engine sample's account and purchase (a fresh start from one doesn't carry the purchase).
    /// The practice budget is made from the sample too, but has its own bar (GuidePractice.swift).
    static func isSample(_ budget: JSON) -> Bool {
        guard !GuidePractice.isPractice(budget) else { return false }
        return budget["sample"].isObject
            || (budget.row("accounts", id: "sample-checking") != nil && budget.row("transactions", id: "sample-market") != nil)
    }

    /// The budget leaving a sample goes to: the one it was opened from, else the one opened most recently.
    static func sampleExit(from sample: JSON, library: [JSON]) -> JSON? {
        // The library lists budgets in Trash and ones kept for recovery too: neither can be opened.
        let others = library.filter { !$0.flag("current") && !$0.flag("missing") && ["", "active"].contains($0.text("lifecycle")) }
        return others.first { $0.text("id") == sample["sample"].text("from") } ?? others.first
    }

}

/// Leaving the sample budget with no budget of your own yet: the sample's library id, and whether to
/// delete it once the new budget opens.
struct SampleExit: Identifiable {
    var id: String
    var delete: Bool
}

/// Over a sample budget, as the desktop's banner: back to your own budget, deleting the sample on the
/// way if you like. With no budget of your own yet, both start one from the welcome screen.
struct SampleBanner: View {
    @Environment(BudgetStore.self) private var store
    @State private var library: [JSON] = []
    @State private var exit: SampleExit?
    @State private var working = false

    var body: some View {
        let own = StarterBudget.sampleExit(from: store.budget ?? [:], library: library) != nil
        VStack(alignment: .leading, spacing: 12) {
            Label {
                (Text("This is a sample budget.").bold() + Text(verbatim: " ") + Text("Try anything here; your own budget is separate."))
                    .fixedSize(horizontal: false, vertical: true)
            } icon: {
                Image(systemName: "sparkles").foregroundStyle(Color.urAccent)
            }
            .font(.subheadline)
            HStack(spacing: 10) {
                Button(own ? "Go to my budget" : "Create my budget") { leave(delete: false) }
                    .buttonStyle(.borderedProminent)
                Button("Delete sample") { leave(delete: true) }
                    .buttonStyle(.bordered)
            }
            .controlSize(.small)
            .disabled(working || store.busy)
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.urAccent.opacity(0.08), in: RoundedRectangle(cornerRadius: 18, style: .continuous))
        .task { library = (try? await store.listBudgets()) ?? [] }
        .sheet(item: $exit, onDismiss: SetupSession.shared.begin) { WelcomeView(leaving: $0) }
    }

    /// Opens the budget to go back to and deletes the sample once it's closed; with none, starts one.
    private func leave(delete: Bool) {
        guard !working else { return }
        working = true
        let sample = store.budget ?? [:]
        Task {
            defer { working = false }
            do {
                library = try await store.listBudgets()
                guard let id = library.first(where: { $0.flag("current") })?.text("id") else { return }
                guard let target = StarterBudget.sampleExit(from: sample, library: library) else {
                    exit = SampleExit(id: id, delete: delete)
                    return
                }
                let targetId = target.text("id")
                try await store.perform { repository in ((), try await repository.open(id: targetId)) }
                if delete {
                    _ = try await store.deleteBudget(id: id)
                    store.showToast(String(localized: "Deleted the sample budget."))
                } else {
                    store.showToast(String(localized: "Opened \(target.text("name"))"))
                }
            } catch {
                store.error = error.localizedDescription
            }
        }
    }
}
