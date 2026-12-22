import SwiftUI

/// The walkthrough open over the app, asked for by the first screen or by Budget's setup card. It
/// stands over both, at the app's root: making the budget takes the first screen away under it.
@MainActor @Observable
final class SetupSession {
    static let shared = SetupSession()

    struct Request: Identifiable {
        let id = UUID()
        /// The step to open on, for the open budget; nil for a budget that isn't made yet.
        var step: Int?
        /// Set when leaving the sample for a budget of one's own.
        var leaving: SampleExit?
    }
    var request: Request?
    /// One asked for from a sheet, which opens once the sheet has gone (`begin`).
    var waiting: Request?

    func begin() {
        guard let next = waiting else { return }
        waiting = nil
        request = next
    }
}

/// A walkthrough in progress. Before the budget exists the answers are a draft kept on the device,
/// and the engine builds the budget from them when they're skipped or assigned (setup.rs). On a
/// budget that exists each step is saved as one change to it (setup/open.rs `edits`).
@MainActor @Observable
final class SetupFlow {
    static let steps = 5

    /// What's typed. On an open budget it holds only the step's own answers, until they're saved.
    var answers: SetupDraft {
        didSet {
            error = nil
            if drafting, created == nil { answers.save() }
        }
    }
    /// An open budget's unused categories to leave out.
    var removed: Set<String> = []
    /// The leftover goes to the spare category too.
    var toSpare = false
    /// The last step's choice, and its weekly reminder.
    var keep = SetupRoute.type
    var reminder: Bool

    /// The budget isn't made yet.
    private(set) var drafting: Bool
    private(set) var step: Int
    private(set) var page: SetupPage?
    private(set) var plan: SetupPlan?
    private(set) var templates: [BudgetTemplate] = []
    private(set) var busy = false
    private(set) var error: String?
    /// The way the last step change went, for the pages to follow.
    private(set) var forward = true
    private(set) var closed = false

    private let store: BudgetStore
    private let month = Dates.currentMonth
    private var leaving: SampleExit?
    /// The draft as a budget, with its plan (`setupDraft`).
    private var built: JSON?
    /// The open budget the walkthrough is on: another one opened under it ends it.
    private var on: String?
    /// The budget made from the draft: made once, however often opening it is tried.
    private var created: String?

    init(_ request: SetupSession.Request, store: BudgetStore, defaults: UserDefaults = .standard) {
        self.store = store
        leaving = request.leaving
        drafting = request.step == nil
        reminder = defaults.string(forKey: Guide.reminderKey) != "off"
        if let step = request.step {
            on = store.budgetKey
            self.step = min(Self.steps, max(1, step))
            let budget = store.budget ?? [:]
            var blank = SetupDraft(name: "", format: SetupFormat(currency: store.currency, number: LibraryNumberFormat(budget: budget), date: budget.text("dateFormat", "iso")))
            blank.accounts = budget.rows("accounts").isEmpty ? [SetupAccount()] : []
            answers = blank
            keep = SetupMarks.shared.mark(store.budgetKey)?.keep ?? .type
        } else {
            let draft = SetupDraft.load(defaults) ?? SetupDraft()
            answers = draft
            step = draft.step
        }
    }

    var format: SetupFormat { answers.format }
    /// Money typed in a draft shows; an open budget's is hidden while amounts are (AmountPrivacy).
    func money(_ cents: Int64) -> String { drafting ? format.exact(cents) : Money.format(cents, currency: format.currency) }

    // MARK: What the steps show

    /// The budget's own categories, when it has some; else a template is offered.
    var existing: [SetupPage.Group]? { page.flatMap { $0.groups.isEmpty ? nil : $0.groups } }
    var template: BudgetTemplate? { templates.first { $0.id == answers.template } }
    /// The categories the second step adds.
    var adding: [SetupCategory] { existing == nil ? answers.categories(template) : answers.ownCategories() }
    /// The categories the third step asks about.
    var costed: [SetupCategory] { drafting ? answers.categories(template) : page?.costed ?? [] }

    var cash: Int64 { SetupNotes.cash(page, answers.accounts, format) }
    var cards: [SetupNotes.Card] { SetupNotes.cards(page, answers.accounts, format) }
    var cost: Int64 { costed.reduce(0) { $0 + (answers.amounts[$1.id]?.monthly(format) ?? 0) } }

    /// The running total over the step's button.
    var note: SetupLine? {
        switch step {
        case 1: return SetupNotes.accounts(cash: cash, cards: cards, money)
        case 3: return SetupNotes.cost(cost, cash: cash, cards: cards, money)
        default: return nil
        }
    }
    var noteWarns: Bool { step == 3 && cost > cash }

    /// The step's own reads are in.
    var ready: Bool {
        guard drafting || page != nil else { return false }
        switch step {
        case 2: return existing != nil || !templates.isEmpty
        case 3: return !drafting || !templates.isEmpty
        case 4: return plan != nil
        default: return true
        }
    }

    // MARK: Moving between the steps

    /// The templates, and an open budget as it stands. Opened on a budget, its card shows from now
    /// on, so leaving at any step keeps the way back in.
    func start() async {
        if templates.isEmpty { templates = await Task.detached { BudgetTemplate.all() }.value }
        guard !drafting else { return }
        SetupMarks.shared.update(store.budgetKey) { $0.card = true }
        await read()
    }

    /// The open budget again, as a change made here or brought in by sync leaves it.
    func read() async {
        guard !drafting else { return }
        guard store.budgetKey == on else { closed = true; return }
        guard let reply = try? await store.query("setupPage") else { return }
        page = SetupPage(reply)
        if step == 3 { fillAmounts() }
    }

    private func go(_ next: Int) {
        error = nil
        forward = next > step
        if drafting { answers.step = min(4, next) }
        if next == 3, !drafting { fillAmounts() }
        if next == 4 { plan = nil }
        step = next
    }

    /// Back is left out where there's nothing behind: an open budget's first step, and the last
    /// one, where the budget is made and funded. Back from a draft's first step leaves it, kept.
    var canGoBack: Bool { step < Self.steps && (drafting || step > 1) }
    func back() {
        if step == 1 { closed = true } else { go(step - 1) }
    }

    /// The third step opens on what the budget says a month costs already.
    private func fillAmounts() {
        for category in page?.categories ?? [] where category.plain && category.target > 0 && answers.amounts[category.id] == nil {
            answers.amounts[category.id] = SetupAmount(text: format.editable(category.target))
        }
        if answers.income.isEmpty, let income = page?.expectedIncome, income > 0 { answers.income = format.editable(income) }
    }

    /// What giving the money its jobs would do: of the draft as a budget, or of the open one.
    func loadPlan() async {
        guard step == 4, created == nil || !drafting else { return }
        do {
            if drafting {
                let params: JSON = ["answers": answers.answers(at: 4), "month": .string(month)]
                let reply = try await Task.detached(priority: .userInitiated) { try NativeCore.engine("setupDraft", params: params) }.value
                guard !Task.isCancelled else { return }
                built = reply["budget"]
                plan = SetupPlan(reply["plan"])
            } else {
                let reply = try await store.query("setupPlan", ["month": .string(month)])
                guard !Task.isCancelled else { return }
                plan = SetupPlan(reply)
            }
        } catch {
            if !Task.isCancelled { self.error = error.localizedDescription }
        }
    }

    // MARK: The step's button

    var action: String {
        switch step {
        case 4: return String(localized: "Assign it")
        case 5: return String(localized: "Finish")
        default: return String(localized: "Next")
        }
    }

    func next() {
        guard !busy, ready else { return }
        switch step {
        case 1:
            if let problem = SetupNotes.accountsProblem(answers.accounts, existing: page?.accounts.count ?? 0, format) { error = problem; return }
            save(["step": "accounts", "accounts": .array(answers.accounts.filter(\.named).map { $0.answer(format) })]) { self.answers.accounts = [] }
        case 2:
            let leaving = (existing ?? []).flatMap(\.categories).filter { $0.unused && removed.contains($0.id) }.map(\.id)
            if (existing ?? []).flatMap(\.categories).count - leaving.count + adding.count <= 0 {
                error = String(localized: "Keep or add at least one category to go on.")
                return
            }
            var step: JSON = ["step": "categories", "added": JSON(answers.added), "removed": JSON(leaving)]
            if existing == nil {
                step["template"] = .string(answers.template)
                step["leftOut"] = JSON(answers.leftOut.sorted())
            }
            save(step) {
                self.removed = []
                self.answers.leftOut = []
                self.answers.added = []
            }
        case 3:
            let listed = costed.map { answers.amounts[$0.id] ?? SetupAmount() }
            if let problem = SetupNotes.amountsProblem(listed.map(\.text) + [answers.income], format) { error = problem; return }
            let amounts = Dictionary(uniqueKeysWithValues: zip(costed.map(\.id), listed))
            save(["step": "amounts", "amounts": .array(SetupDraft.amounts(amounts, format)), "expectedIncome": .int(format.size(answers.income))]) {
                self.answers.amounts = [:]
                self.answers.income = ""
            }
        case 4: assign()
        default: finish()
        }
    }

    /// Goes on to the next step: straight away in a draft, and on an open budget once the step's
    /// answers are in it, as one change Undo takes back.
    private func save(_ answered: JSON, then clear: @escaping () -> Void) {
        let next = step + 1
        guard !drafting else { return go(next) }
        run {
            try await self.commit(answered)
            await self.read()
            clear()
            self.go(next)
        }
    }

    private func commit(_ answered: JSON) async throws {
        let edits = try await store.query("setupEdits", ["answers": answered])
        try await store.committing(edits.array.map { ($0.text("method"), $0["params"]) })
    }

    private func run(_ work: @escaping () async throws -> Void) {
        guard !busy else { return }
        busy = true
        error = nil
        Task {
            do { try await work() } catch { self.error = error.localizedDescription }
            busy = false
        }
    }

    /// Skip setup makes the budget from what's been answered up to this step. On an open one it only leaves.
    func skip() {
        guard drafting else { closed = true; return }
        run {
            let answers = self.answers.answers(at: self.step)
            let budget: JSON
            if self.step == 4, let built = self.built { budget = built } else {
                budget = try await Task.detached(priority: .userInitiated) { try NativeCore.engine("setupBudget", params: ["answers": answers]) }.value
            }
            try await self.make(budget)
            self.closed = true
        }
    }

    /// Saves the draft's budget and opens it. From here on the walkthrough works on that budget.
    private func make(_ budget: JSON) async throws {
        let id: String
        if let created { id = created } else {
            id = try await store.service("create_budget", ["budget": budget]).string
            created = id
            SetupDraft.clear()
        }
        try await store.perform { ((), try await $0.open(id: id)) }
        on = store.budgetKey
        SetupMarks.shared.update(on) { $0.card = true }
        drafting = false
        answers.accounts = []
        answers.leftOut = []
        answers.added = []
        answers.amounts = [:]
        answers.income = ""
        await read()
        leaveSample()
    }

    /// The sample left for this budget, deleted if that was asked.
    private func leaveSample() {
        guard let leaving, leaving.delete else { return }
        self.leaving = nil
        let store = store
        Task {
            do {
                _ = try await store.deleteBudget(id: leaving.id)
                store.showToast(String(localized: "Deleted the sample budget."))
            } catch {
                store.error = error.localizedDescription
            }
        }
    }

    private func assign() {
        let toSpare = toSpare
        run {
            if self.drafting, let built = self.built { try await self.make(built) }
            // The budget is made and open by now: a failure here can be tried again on it.
            try await self.commit(["step": "assign", "month": .string(self.month), "toSpare": .bool(toSpare)])
            SetupMarks.shared.update(self.store.budgetKey) { $0.assigned = true }
            self.go(5)
        }
    }

    /// Budget says so once, with the first thing to do for the way that was chosen. The weekly
    /// reminder asks to notify only now, and stays off if that's refused.
    private func finish() {
        let store = store, keep = keep
        if keep == .type {
            let defaults = UserDefaults.standard
            if reminder {
                defaults.set("on", forKey: Guide.reminderKey)
                Task {
                    guard await !GuideReminder.turnOn() else { return }
                    defaults.set("off", forKey: Guide.reminderKey)
                    store.showToast(String(localized: "Notifications are off for UrBudget. Allow them in the Settings app to get the reminder."))
                }
            } else {
                defaults.set("off", forKey: Guide.reminderKey)
                GuideReminder.turnOff()
            }
        }
        SetupMarks.shared.update(store.budgetKey) {
            $0.keep = keep
            $0.ready = true
        }
        closed = true
    }
}
