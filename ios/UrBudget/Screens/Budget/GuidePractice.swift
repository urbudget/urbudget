import SwiftUI

/// Practice (docs/plans/learn-the-method-2.md, part 4): the sample budget under the name Practice,
/// a budget of its own in the library, kept on this device only (as the sample is), with ten small
/// tasks the engine checks (`guideTasks`). Learn's card and a lesson's Try it open it, remembering
/// the budget to come back to; Leave practice opens that one again. The person's own budgets aren't
/// touched.
@MainActor @Observable
final class GuidePractice {
    static let shared = GuidePractice()

    /// The task picked (from Tasks, a lesson's Try it, or Next task); nil for the first not done.
    var picked: String?
    /// Opening, leaving or starting over is under way.
    private(set) var working = false

    /// Whether a budget is the practice budget, marked so when it's made.
    nonisolated static func isPractice(_ budget: JSON?) -> Bool { budget?["practice"].isObject == true }

    /// Whether a library entry is the practice budget: never offered to sync.
    nonisolated static func isPractice(entry id: String, defaults: UserDefaults = .standard) -> Bool {
        !id.isEmpty && defaults.string(forKey: Guide.practiceKey) == id
    }

    /// The budgets that can be opened: not in Trash, not a copy kept for recovery, not missing.
    private static func usable(_ library: [JSON]) -> [JSON] {
        library.filter { !$0.flag("missing") && ["", "active"].contains($0.text("lifecycle")) }
    }

    /// Opens the practice budget, making it first if there's none, on `task` when one is given.
    func open(_ store: BudgetStore, task: String? = nil) {
        if let task { picked = task }
        guard !working, !Self.isPractice(store.budget) else { return }
        working = true
        let model = store.budget ?? [:]
        let currency = store.currency
        Task {
            defer { working = false }
            do {
                let library = Self.usable(try await store.listBudgets())
                if let current = library.first(where: { $0.flag("current") })?.text("id"), !Self.isPractice(entry: current) {
                    UserDefaults.standard.set(current, forKey: Guide.practiceFromKey)
                }
                if let kept = UserDefaults.standard.string(forKey: Guide.practiceKey), library.contains(where: { $0.text("id") == kept }) {
                    try await store.perform { repository in ((), try await repository.open(id: kept)) }
                } else {
                    let id: String = try await store.perform { repository in
                        let (id, snapshot) = try await repository.createPractice(currency: currency, like: model)
                        return (id, snapshot)
                    }
                    UserDefaults.standard.set(id, forKey: Guide.practiceKey)
                    UserDefaults.standard.removeObject(forKey: Guide.tasksKey)
                }
            } catch {
                store.error = BudgetStore.readable(error)
            }
        }
    }

    /// Opens the budget practice was opened from, else the one opened most recently.
    func leave(_ store: BudgetStore) {
        guard !working else { return }
        working = true
        Task {
            defer { working = false }
            do {
                let library = Self.usable(try await store.listBudgets())
                let others = library.filter { !$0.flag("current") && !Self.isPractice(entry: $0.text("id")) }
                let from = UserDefaults.standard.string(forKey: Guide.practiceFromKey)
                guard let target = others.first(where: { $0.text("id") == from })
                        ?? others.max(by: { $0.text("lastOpened") < $1.text("lastOpened") }) else { return }
                let id = target.text("id")
                try await store.perform { repository in ((), try await repository.open(id: id)) }
                UserDefaults.standard.removeObject(forKey: Guide.practiceFromKey)
                picked = nil
            } catch {
                store.error = BudgetStore.readable(error)
            }
        }
    }

    /// A fresh practice budget in place of this one, every task to do again. The old one goes for
    /// good: it was only ever on this device.
    func startOver(_ store: BudgetStore) {
        guard !working else { return }
        working = true
        let model = store.budget ?? [:]
        let currency = store.currency
        Task {
            defer { working = false }
            do {
                let old = UserDefaults.standard.string(forKey: Guide.practiceKey)
                let id: String = try await store.perform { repository in
                    let (id, snapshot) = try await repository.createPractice(currency: currency, like: model)
                    return (id, snapshot)
                }
                UserDefaults.standard.set(id, forKey: Guide.practiceKey)
                UserDefaults.standard.removeObject(forKey: Guide.tasksKey)
                picked = nil
                if let old, old != id {
                    _ = try? await store.service("library_trash", ["id": .string(old)])
                    _ = try? await store.service("library_purge", ["id": .string(old)])
                    SavedViews.forget(.standard, budget: old)
                }
            } catch {
                store.error = BudgetStore.readable(error)
            }
        }
    }
}

extension BudgetRepository {
    /// Makes the practice budget for today in `currency`, written in `model`'s number and date
    /// formats (the budget practice is opened from), kept on this device only, and opens it.
    func createPractice(currency: String, like model: JSON) throws -> (String, BudgetSnapshot) {
        var budget = try NativeCore.engine("practiceBudget", params: ["month": .string(Dates.currentMonth), "today": .string(Dates.today),
                                                                    "currency": .string(currency.uppercased())])
        budget["practice"] = [:]
        for key in ["numberFormat", "dateFormat"] where model.has(key) && !model[key].isNull { budget[key] = model[key] }
        let id = try NativeCore.service("create_budget", ["budget": budget, "localOnly": true]).string
        return (id, try open(id: id))
    }
}

/// The practice task at the top of Budget while the practice budget is open: which task of ten,
/// what to do, and once the engine sees it done, what to notice and Next task. Its menu has the
/// tasks, Start over and Leave practice.
struct GuidePracticeBar: View {
    var tasks: () -> Void
    @Environment(BudgetStore.self) private var store
    @AppStorage(Guide.tasksKey) private var tasksDone = ""
    @State private var words: [GuideTaskWords] = []

    var body: some View {
        let practice = GuidePractice.shared
        let done = Guide.seen(tasksDone)
        let order = words.map(\.id)
        let current = Guide.currentTask(order, done: done, picked: practice.picked)
        let task = words.first { $0.id == current }
        let finished = task.map { done.contains($0.id) } ?? false
        let all = !order.isEmpty && order.allSatisfy(done.contains)
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Label("Practice", systemImage: "graduationcap.fill").font(.subheadline.weight(.bold)).foregroundStyle(Color.urAccent)
                if let index = order.firstIndex(where: { $0 == current }) {
                    Text(verbatim: "·").foregroundStyle(Color.secondary).accessibilityHidden(true)
                    Text("Task \(index + 1) of \(order.count)").font(.subheadline).foregroundStyle(Color.secondary)
                }
                Spacer(minLength: 4)
                Menu {
                    Button(action: tasks) { Label("Tasks", systemImage: "checklist") }
                    Button { practice.startOver(store) } label: {
                        Label(String(localized: "guide.startOver", defaultValue: "Start over", comment: "Makes the practice budget afresh."),
                              systemImage: "arrow.counterclockwise")
                    }
                    Divider()
                    Button { practice.leave(store) } label: { Label("Leave practice", systemImage: "rectangle.portrait.and.arrow.right") }
                } label: {
                    Image(systemName: "ellipsis.circle").font(.body.weight(.semibold)).frame(width: 32, height: 28)
                }
                .accessibilityLabel("Tasks")
                .disabled(practice.working)
            }
            if let task {
                Text(task.title).font(.headline).fixedSize(horizontal: false, vertical: true)
                if finished {
                    Label { Text(task.done).fixedSize(horizontal: false, vertical: true) } icon: {
                        Image(systemName: "checkmark.circle.fill").foregroundStyle(Color.urPositive)
                    }
                    .font(.subheadline)
                    if all && Guide.nextTask(after: task.id, order, done: done) == nil {
                        Text("All done: you've tried every task.").font(.subheadline.weight(.semibold)).foregroundStyle(Color.urPositive)
                    } else {
                        Button("Next task") { withAnimation(.snappy) { practice.picked = Guide.nextTask(after: task.id, order, done: done) } }
                            .buttonStyle(.borderedProminent).controlSize(.small)
                    }
                } else {
                    Text(task.hint).font(.subheadline).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.urAccent.opacity(0.08), in: RoundedRectangle(cornerRadius: 18, style: .continuous))
        .overlay { RoundedRectangle(cornerRadius: 18, style: .continuous).strokeBorder(Color.urAccent.opacity(0.35), lineWidth: 1) }
        .animation(.snappy, value: current)
        .animation(.snappy, value: finished)
        .task { if words.isEmpty { words = await Task.detached(priority: .userInitiated) { Guide.learn()?.tasks ?? [] }.value } }
        // Checked against the budget as it is after each change: the task on show, once done,
        // stays on show with what to notice until Next task.
        .task(id: "\(store.version)|\(current ?? "")|\(words.count)") {
            guard let current, !done.contains(current) else { return }
            guard let reply = try? await store.query("guideTasks", ["month": .string(Dates.currentMonth)]), !Task.isCancelled else { return }
            if reply.array.contains(where: { $0.text("id") == current && $0.flag("done") }) {
                practice.picked = current
                withAnimation(.snappy) { tasksDone = Guide.marking(current, seen: tasksDone) }
            }
        }
    }
}

/// The ten tasks, each ticked once done here; any can be picked.
struct GuidePracticeTasks: View {
    @Environment(\.dismiss) private var dismiss
    @AppStorage(Guide.tasksKey) private var tasksDone = ""
    @State private var words: [GuideTaskWords] = []

    var body: some View {
        let done = Guide.seen(tasksDone)
        let current = Guide.currentTask(words.map(\.id), done: done, picked: GuidePractice.shared.picked)
        NavigationStack {
            AppList {
                Section {
                    ForEach(words) { task in
                        Button {
                            GuidePractice.shared.picked = task.id
                            dismiss()
                        } label: {
                            HStack(alignment: .firstTextBaseline, spacing: 12) {
                                Image(systemName: done.contains(task.id) ? "checkmark.circle.fill" : task.id == current ? "circle.inset.filled" : "circle")
                                    .foregroundStyle(done.contains(task.id) ? Color.urPositive : task.id == current ? Color.urAccent : Color.secondary)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(task.title).foregroundStyle(Color.primary).fontWeight(task.id == current ? .semibold : .regular)
                                    Text(task.hint).font(.footnote).foregroundStyle(Color.secondary)
                                }
                                Spacer(minLength: 0)
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityValue(done.contains(task.id) ? String(localized: "Done") : "")
                    }
                } footer: {
                    Text("The practice budget isn't synced.")
                }
            }
            .groupedList()
            .navigationTitle("Tasks")
            .inlineTitle()
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Close") { dismiss() } } }
        }
        .task { words = await Task.detached(priority: .userInitiated) { Guide.learn()?.tasks ?? [] }.value }
    }
}
