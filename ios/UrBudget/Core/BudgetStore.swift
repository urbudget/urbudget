import Foundation
import Observation
import SwiftUI

/// What the screens draw: one committed budget, its month's figures, and the history flags.
struct BudgetSnapshot: Sendable {
    var budget: JSON?
    var summary: JSON?
    var calculationError: String?
    var month: String
    var version: Int
    var identity: String?
    var revision: String
    var undoAvailable: Bool
    var redoAvailable: Bool
    /// The budget was replaced whole (a backup imported or restored, unsaved changes put back):
    /// the same library entry, but nothing any page kept of it still holds.
    var replaced = false
    /// A change made on this device was saved to make this snapshot (an edit, an import, an undo
    /// or a redo): the one the budget's Undo now takes back. Not a load, another month, or what
    /// sync brought in.
    var edited = false
}

/// The serial boundary around the shared engine and the SQLite store, as Android's BudgetRepository
/// with SqliteBudgetStorage. The open budget lives in the store: an edit says what to do
/// (`edit_budget`) and gets back what changed, so no budget crosses to the engine and back. A
/// snapshot is published only after validation, calculation and a durable, revision-checked commit
/// have all succeeded.
actor BudgetRepository {
    /// Sync or another window committed first. The latest budget is in `snapshot`; `message` says
    /// why the change wasn't made again on it, when there's more to say than that it changed.
    struct Conflict: Error {
        var snapshot: BudgetSnapshot
        var message: String?
    }

    /// An edit, Undo or Redo that needs the person's approval (EditReview.swift): nothing was
    /// saved. `review` is what they see; the repository keeps the edit as it was planned, to be
    /// made with the review's key (`approve`) or let go (`release`).
    struct ReviewNeeded: Error { var review: JSON }
    /// The edit waiting on its review: what it was planned on, its steps and as-of day (its month
    /// binds the review), or the history method of an Undo or Redo, or the import service and its
    /// request (`importService`).
    private struct Held {
        var base: JSON
        var plan: [JSON]
        var asOf: String
        var history: String?
        var service: (method: String, request: JSON)?
    }
    private var held: Held?

    /// The light copy: no transaction `source` and no `sourceExport`, which stay in the store. It
    /// must never go back as a whole budget (`save_budget` would erase them); edits send patches.
    private var current: JSON?
    private var token = ""
    private var isNew = true
    private var identity: String?
    private var undoAvailable = false
    private var redoAvailable = false
    private var month = Dates.currentMonth
    private var version = 0
    /// The shown month's totals, of a version, as seen on the day `asOf`.
    private var figures: (version: Int, month: String, asOf: String, value: JSON)?
    private var started = false
    private let folder: URL?

    /// `folder` replaces the app's library folder, for tests.
    init(folder: URL? = nil) { self.folder = folder }

    static func directory() throws -> URL {
        let base = try FileManager.default.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
        return base.appendingPathComponent("UrBudget", isDirectory: true)
    }

    private static let noBudget = String(localized: "Create or import a budget first.")

    /// The store refused a revision it has moved past ("CONFLICT: …").
    private static func isConflict(_ error: Error) -> Bool {
        (error as? AppError)?.message.contains("CONFLICT") == true
    }

    func start() throws -> BudgetSnapshot {
        if !started {
            try NativeCore.initialize(directory: folder ?? Self.directory())
            started = true
            AppLanguage.tellEngine()
        }
        return try load()
    }

    func load() throws -> BudgetSnapshot {
        let reply = try NativeCore.service("load_budget", ["light": true])
        adopt(reply, budget: reply["budget"])
        return snapshot()
    }

    /// A cheap probe when the app returns: reloads only when the revision changed (sync, schedules).
    func refresh() throws -> BudgetSnapshot? {
        guard started else { return nil }
        let status = try NativeCore.service("native_budget_status")
        if status.text("token") == token { return nil }
        return try load()
    }

    /// Enters scheduled transactions that have come due, as desktop does when it opens.
    func applyDueSchedules() throws -> BudgetSnapshot? {
        guard started, !isNew else { return nil }
        // The reply is the new revision alone; the budget is read only if it moved.
        let reply = try NativeCore.service("apply_due_schedules", ["through": .string(Dates.today), "ackOnly": true])
        guard reply.text("token") != token else { return nil }
        return try load()
    }

    func selectMonth(_ value: String) throws -> BudgetSnapshot {
        guard Dates.isMonth(value) else { throw AppError(String(localized: "Choose a valid month.")) }
        month = value
        return snapshot()
    }

    /// `template`: a category template's id (`BudgetTemplate`); without one a new budget has no categories.
    func create(name: String, currency: String, sample: Bool, localOnly: Bool = false, template: String? = nil,
                adjust: (@Sendable (inout JSON) -> Void)? = nil) throws -> BudgetSnapshot {
        // "today": the sample dates none of its purchases after it.
        var params: JSON = ["name": .string(name.trimmingCharacters(in: .whitespaces)), "currency": .string(currency.uppercased()), "month": .string(month),
                            "today": .string(Dates.today)]
        if let template, !sample { params["template"] = .string(template) }
        var budget = try NativeCore.engine(sample ? "sampleBudget" : "defaultBudget", params: params)
        // Marked as the desktop marks its sample, so Budget offers the way back out of it.
        if sample { budget["sample"] = [:] }
        adjust?(&budget)
        let id = try NativeCore.service("create_budget", ["budget": budget, "localOnly": .bool(sample || localOnly)]).string
        return try open(id: id)
    }

    /// A JSON backup replaces the open budget. This is the one place a whole budget is saved: it
    /// comes from the file, complete, never from the light copy.
    func importBudget(_ data: Data) throws -> BudgetSnapshot {
        let budget = try Self.backup(data)
        // calculate validates through the shared engine before anything is written.
        _ = try NativeCore.engine("calculate", budget: budget, params: ["month": .string(month), "asOfMonth": .string(Dates.currentMonth)])
        do {
            try replace(with: budget)
        } catch where Self.isConflict(error) {
            // Sync committed first. Once more over what's stored now, as an edit goes again.
            let fresh = try load()
            do { try replace(with: budget) } catch { throw Conflict(snapshot: fresh, message: Self.isConflict(error) ? nil : error.localizedDescription) }
        }
        var snapshot = try load()
        snapshot.replaced = true
        snapshot.edited = true
        return snapshot
    }

    private func replace(with budget: JSON) throws {
        _ = try NativeCore.service("save_budget", ["budget": budget, "expectedToken": .string(token), "ackOnly": true])
    }

    /// A JSON backup as a budget of its own in the library, which then opens (or fills a new, empty library).
    func importAsNew(_ data: Data) throws -> BudgetSnapshot {
        let budget = try Self.backup(data)
        let id = try NativeCore.service("create_budget", ["budget": budget]).string
        return try open(id: id)
    }

    private static func backup(_ data: Data) throws -> JSON {
        guard data.count <= 32 * 1024 * 1024 else { throw AppError(String(localized: "Choose a JSON backup smaller than 32 MB.")) }
        // Desktop JSON backups are bare budgets; also accept the documented versioned export envelope.
        let bom = Data([0xEF, 0xBB, 0xBF])
        let root = try JSON.parse(data.starts(with: bom) ? data.dropFirst(3) : data)
        let value = root.has("schemaVersion") ? root : root["budget"]
        guard value.has("schemaVersion") else { throw AppError(String(localized: "This file is not a portable UrBudget JSON backup.")) }
        return value
    }

    func edit(_ transform: @Sendable (inout JSON) throws -> Void) throws -> BudgetSnapshot {
        try submit { base in try Self.patchSteps(base, transform) }
    }

    /// An edit, then engine commands each on the last one's result, saved as one change (one undo).
    func edit(_ transform: @Sendable (inout JSON) throws -> Void, then commands: [(String, JSON)]) throws -> BudgetSnapshot {
        try submit { base in
            try Self.patchSteps(base, transform) + commands.map { Self.commandStep($0.0, $0.1) }
        }
    }

    /// With `original`, refuses when that record changed since an editor opened it.
    func command(_ method: String, _ params: JSON, original: (collection: String, record: JSON)? = nil) throws -> BudgetSnapshot {
        try submit { base in
            if let original { try Self.verify(base, original.collection, original.record) }
            return [Self.commandStep(method, params)]
        }
    }

    /// Commands each on the last one's result, as one change (one undo).
    func commands(_ list: [(String, JSON)], original: (collection: String, record: JSON)? = nil) throws -> BudgetSnapshot {
        try submit { base in
            if let original { try Self.verify(base, original.collection, original.record) }
            return list.map { Self.commandStep($0.0, $0.1) }
        }
    }

    private static func commandStep(_ method: String, _ params: JSON) -> JSON { ["method": .string(method), "params": params] }

    /// What `transform` changes on `base`, as one patch step, or no step when it changes nothing.
    private static func patchSteps(_ base: JSON, _ transform: (inout JSON) throws -> Void) throws -> [JSON] {
        var edited = base
        try transform(&edited)
        let patch = BudgetPatch.diff(from: base, to: edited)
        return patch.object.isEmpty ? [] : [["patch": patch]]
    }

    /// One edit, run in the store. `steps` builds it from a budget, or gives none for no change.
    /// When the budget changed underneath just before (sync saving what it downloaded), nothing of
    /// the edit was saved, and it's built again on that version, once: a patch holds whole records,
    /// so it's never resent as it was, and an editor's `original` check still refuses a record that
    /// changed since it opened. Only a second refusal reaches the person.
    private func submit(_ steps: (JSON) throws -> [JSON]) throws -> BudgetSnapshot {
        held = nil
        guard let base = current else { throw AppError(Self.noBudget) }
        let plan = try steps(base)
        if plan.isEmpty { return snapshot() }
        let asOf = Dates.today
        let first: JSON
        do {
            first = try run(plan, asOf: asOf)
        } catch where EditReview.needsReview(error) {
            throw try hold(Held(base: base, plan: plan, asOf: asOf))
        } catch where Self.isConflict(error) {
            let fresh = try load()
            let next: JSON, second: JSON
            do {
                guard let stored = current else { throw AppError(Self.noBudget) }
                let again = try steps(stored)
                if again.isEmpty { return fresh }
                do {
                    (next, second) = (stored, try run(again, asOf: asOf))
                } catch where EditReview.needsReview(error) {
                    throw try hold(Held(base: stored, plan: again, asOf: asOf))
                }
            } catch let review as ReviewNeeded {
                throw review
            } catch {
                throw Conflict(snapshot: fresh, message: Self.isConflict(error) ? nil : error.localizedDescription)
            }
            return applied(next, second, asOf: asOf) // Outside the do: from here it's saved, not a conflict.
        }
        return applied(base, first, asOf: asOf)
    }

    /// `asOf` is the day: the reply's totals are seen on it, as `snapshot`'s are, so day rules
    /// (a loan minimum past due) are right at once. Its month binds a review.
    private func run(_ steps: [JSON], asOf: String, approval: String? = nil) throws -> JSON {
        var request: JSON = ["steps": .array(steps), "expectedToken": .string(token), "month": .string(month),
                             "asOfMonth": .string(String(asOf.prefix(7))), "asOfDate": .string(asOf), "light": true]
        if let approval { request["approval"] = ["previewKey": .string(approval)] }
        return try NativeCore.service("edit_budget", request)
    }

    /// Keeps an edit that needs approval, with its review: `edit_preview` of the same steps on the
    /// same revision (so the key matches what the edit makes), or `history_peek` for Undo and Redo.
    private func hold(_ edit: Held) throws -> ReviewNeeded {
        let review: JSON
        if let method = edit.history {
            review = try NativeCore.service("history_peek", ["redo": .bool(method == "redo_budget"), "expectedToken": .string(token)])
        } else {
            review = try NativeCore.service("edit_preview", ["steps": .array(edit.plan), "expectedToken": .string(token),
                                                             "asOfMonth": .string(String(edit.asOf.prefix(7)))])
        }
        held = edit
        return ReviewNeeded(review: review)
    }

    /// Makes the held edit with the key of the review the person approved. A review gone stale
    /// (the budget or the edit changed) is reviewed again and asked again; a budget that changed
    /// underneath is a conflict, as for any edit.
    func approve(_ key: String) throws -> BudgetSnapshot {
        guard let edit = held else { return snapshot() }
        if let service = edit.service {
            var request = service.request
            request["approval"] = ["previewKey": .string(key)]
            held = nil
            return try imported(service.method, request, base: edit.base)
        }
        let reply: JSON
        do {
            if let method = edit.history {
                reply = try NativeCore.service(method, ["patchOnly": true, "expectedToken": .string(token), "month": .string(month),
                                                        "asOfMonth": .string(String(edit.asOf.prefix(7))),
                                                        "asOfDate": .string(edit.asOf), "light": true,
                                                        "approval": ["previewKey": .string(key)]])
            } else {
                reply = try run(edit.plan, asOf: edit.asOf, approval: key)
            }
        } catch where EditReview.needsReview(error, keySent: true) {
            throw try hold(edit)
        } catch where Self.isConflict(error) {
            held = nil
            throw Conflict(snapshot: try load())
        }
        held = nil
        return applied(edit.base, reply, asOf: edit.asOf)
    }

    /// Lets the held edit go: nothing was saved. The budget as this repository has it, which a
    /// conflict met on the way may have brought up to date.
    func release() -> BudgetSnapshot {
        held = nil
        return snapshot()
    }

    /// The edit is saved, and `reply` says what it changed. Nothing here may read as a failed edit:
    /// the screen would stay on the budget from before it, and trying again would make it twice.
    private func applied(_ base: JSON, _ reply: JSON, asOf: String) -> BudgetSnapshot {
        // A step that changed nothing, or an undo with nothing to take back, saves nothing and
        // keeps the revision.
        let saved = reply.text("token") != token
        token = reply.text("token")
        isNew = reply["isNew"].bool
        if !reply.text("databasePath").isEmpty { identity = reply.text("databasePath") }
        undoAvailable = reply["undoAvailable"].bool
        redoAvailable = reply["redoAvailable"].bool
        if !reply["patch"].object.isEmpty {
            let next = BudgetPatch.apply(reply["patch"], to: base)
            current = next
            version += 1
            figures = nil
            Money.configure(budget: next)
        }
        // Null after an undo whose totals failed: `snapshot` asks for them.
        if reply["summary"].isObject { figures = (version, month, asOf, reply["summary"]) }
        var result = snapshot()
        result.edited = saved
        return result
    }

    /// An editor's record must still be the one it opened, so it never saves over a change from sync.
    static func verify(_ budget: JSON, _ collection: String, _ original: JSON) throws {
        let identity = collection == "loans" ? "accountId" : "id"
        let current = budget.rows(collection).first { $0.text(identity) == original.text(identity) }
        if current != original {
            throw AppError(String(localized: "Your budget changed while this editor was open. Close it and reopen to review the latest values."))
        }
    }

    func undo() throws -> BudgetSnapshot { try history("undo_budget") }
    func redo() throws -> BudgetSnapshot { try history("redo_budget") }

    private func history(_ method: String) throws -> BudgetSnapshot {
        held = nil
        guard let base = current else { return snapshot() }
        let asOf = Dates.today
        let reply: JSON
        do {
            reply = try NativeCore.service(method, ["patchOnly": true, "expectedToken": .string(token), "month": .string(month),
                                                    "asOfMonth": .string(String(asOf.prefix(7))), "asOfDate": .string(asOf),
                                                    "light": true])
        } catch where EditReview.needsReview(error) {
            // A protected change (F05): its review first; nothing moved.
            throw try hold(Held(base: base, plan: [], asOf: asOf, history: method))
        } catch where Self.isConflict(error) {
            throw Conflict(snapshot: try load())
        }
        return applied(base, reply, asOf: asOf)
    }

    /// A service that commits to the open budget (bank and YNAB imports, sync, assistant changes):
    /// it carries the revision this repository holds, then the committed budget is reloaded.
    func commitService(_ method: String, _ params: JSON) throws -> (JSON, BudgetSnapshot) {
        var request = params
        if !request.has("expectedToken") && !token.isEmpty { request["expectedToken"] = .string(token) }
        do {
            let before = token
            let value = try NativeCore.service(method, request)
            var snapshot = try load()
            snapshot.replaced = Self.replacesBudget.contains(method)
            snapshot.edited = snapshot.revision != before
            return (value, snapshot)
        } catch where Self.isConflict(error) {
            throw Conflict(snapshot: try load())
        }
    }

    /// A bank connection's or brokerage's import (`simplefin_import`, `ibkr_apply`, `ibkr_import`),
    /// committed like `commitService`. One that needs the person's approval (F05) saves nothing and
    /// answers with its review: it's held, to be made again with the review's key (`approve`).
    func importService(_ method: String, _ params: JSON) throws -> BudgetSnapshot {
        held = nil
        var request = params
        if !request.has("expectedToken") && !token.isEmpty { request["expectedToken"] = .string(token) }
        return try imported(method, request, base: current ?? [:])
    }

    private func imported(_ method: String, _ request: JSON, base: JSON) throws -> BudgetSnapshot {
        let (reply, snapshot) = try commitService(method, request)
        if reply["review"].isObject {
            held = Held(base: base, plan: [], asOf: Dates.currentMonth, service: (method, request))
            throw ReviewNeeded(review: reply["review"])
        }
        return snapshot
    }

    /// Services that put a whole other budget in the open one's place.
    private static let replacesBudget: Set<String> = ["restore_backup_file", "commit_budget"]

    /// The revision of the open budget, for services that check it themselves.
    var revision: String { token }

    func listBudgets() throws -> [JSON] { try NativeCore.service("library_snapshot")["entries"].array }

    func open(id: String) throws -> BudgetSnapshot {
        // Its reply is the whole budget without `sourceExport`: never adopted, so nothing can save it back.
        _ = try NativeCore.service("library_open", ["id": .string(id)])
        return try load()
    }

    func deleteBudget(id: String) throws -> [JSON] { try NativeCore.service("library_trash", ["id": .string(id)])["library"]["entries"].array }

    /// The open budget as a portable JSON backup: the whole of it, read from the store, with
    /// everything the light copy leaves out. Compact, or a large budget's backup could pass the
    /// import limit in indentation alone.
    func exportData() throws -> Data {
        guard current != nil, case .string(let text) = try NativeCore.service("export_budget", ["compact": true]) else { throw AppError(Self.noBudget) }
        return Data(text.utf8)
    }

    private func adopt(_ reply: JSON, budget: JSON) {
        token = reply.text("token")
        isNew = reply["isNew"].bool
        let path = reply.text("databasePath")
        identity = path.isEmpty ? nil : path
        undoAvailable = reply["undoAvailable"].bool
        redoAvailable = reply["redoAvailable"].bool
        current = isNew || !budget.isObject ? nil : budget
        version += 1
        if let current { Money.configure(budget: current) }
    }

    /// What's shown, with its month's totals. They're asked of the store at the revision they'll be
    /// published with; if it has moved on (sync), what it holds now is loaded, so rows and totals
    /// are always of one revision.
    private func snapshot(catchingUp: Bool = true) -> BudgetSnapshot {
        var snapshot = BudgetSnapshot(budget: current, summary: nil, calculationError: nil, month: month, version: version,
                                      identity: identity, revision: token, undoAvailable: undoAvailable, redoAvailable: redoAvailable)
        guard current != nil else { return snapshot }
        // One clock read for the day and its month. The day lets day rules apply, such as a loan
        // minimum past due (funding.rs); totals after an edit are seen on the edit's day too, so
        // they're kept for that day only.
        let today = Dates.today
        let asOf = String(today.prefix(7))
        if let figures, figures.version == version, figures.month == month, figures.asOf == today {
            snapshot.summary = figures.value
            return snapshot
        }
        do {
            // calculate validates through the shared engine before producing any totals.
            let value = try NativeCore.service("query_budget", ["method": "calculate", "params": ["month": .string(month), "asOfMonth": .string(asOf),
                                                                                                    "asOfDate": .string(today)],
                                                                "expectedToken": .string(token)])
            figures = (version, month, today, value)
            snapshot.summary = value
        } catch where Self.isConflict(error) && catchingUp {
            guard let reply = try? NativeCore.service("load_budget", ["light": true]) else {
                snapshot.calculationError = error.localizedDescription
                return snapshot
            }
            adopt(reply, budget: reply["budget"])
            return self.snapshot(catchingUp: false)
        } catch {
            snapshot.calculationError = error.localizedDescription
        }
        return snapshot
    }
}

/// A short message above the tab bar, with Undo for the last change when it offers it, or
/// another action (adding a payee rule) in its place. It can also offer something more on a
/// line of its own (categorizing an import's transactions with the assistant). A few stand at
/// once, the newest in front (UI/Toasts.swift).
struct Toast: Identifiable, Equatable {
    /// How many show at once; a fourth puts the oldest away.
    static let most = 3

    let id = UUID()
    var message: String
    var undo: Bool
    /// The store's count of changes when this was shown (`BudgetStore.edits`). Its Undo is for
    /// that change, and goes once a later one is saved.
    var edit = 0
    var action: ToastAction?
    var offer: ToastAction?

    // Whether it still offers Undo is part of it: a message that stops offering it is drawn again.
    static func == (a: Toast, b: Toast) -> Bool { a.id == b.id && a.undo == b.undo }
}

struct ToastAction {
    var label: String
    var run: @MainActor () -> Void
}

/// The app's one budget, published to the screens on the main thread. Every change goes through the
/// repository in the order it was made; reads and previews run beside it on the published snapshot.
@MainActor @Observable
final class BudgetStore {
    private(set) var loading = true
    private(set) var busy = false
    /// Set only with a new `version`, so it's always a change: screens are told without the two
    /// whole budgets being compared first, which an observed property's setter otherwise does on
    /// the main thread (a large budget took several milliseconds every edit).
    private(set) var budget: JSON? {
        get { access(keyPath: \.budget); return budgetValue }
        set { withMutation(keyPath: \.budget) { budgetValue = newValue } }
    }
    @ObservationIgnored private var budgetValue: JSON?
    private(set) var summary: JSON?
    private(set) var calculationError: String?
    private(set) var month = Dates.currentMonth
    /// Changes whenever the budget does, so screens can key derived models on it cheaply.
    private(set) var version = 0
    private(set) var identity: String?
    /// Counts the times the open budget was replaced whole (`BudgetSnapshot.replaced`).
    private(set) var generation = 0
    /// Who what pages keep belongs to (`PageKeep`): this budget, as it has been since it was
    /// opened or last replaced whole. Another budget, or this one replaced, is another owner.
    var pageOwner: String? { identity.map { "\($0)#\(generation)" } }
    /// The published budget's storage revision. A review screen (bank or YNAB import) passes the
    /// revision it showed as `expectedToken`, so the commit is refused if the budget changed since.
    private(set) var revision = ""
    private(set) var undoAvailable = false
    private(set) var redoAvailable = false
    var error: String?
    /// The messages showing, oldest first.
    var toasts: [Toast] = []
    /// Counts the changes made on this device that the budget's Undo takes back, one for every
    /// saved edit, import, undo and redo. Another month, a reload and what sync brings in aren't
    /// counted: Undo still takes back the same change after them.
    @ObservationIgnored private(set) var edits = 0

    @ObservationIgnored let repository: BudgetRepository

    /// `repository` replaces the app's own, for tests.
    init(repository: BudgetRepository = BudgetRepository()) { self.repository = repository }
    @ObservationIgnored private var tail: Task<Void, Never>?
    @ObservationIgnored private var pending = 0
    @ObservationIgnored private var lastForeground = Date.distantPast

    var currency: String { budget?.text("currency") ?? "SAR" }
    /// The open budget's subcategories, indexed once per version (Request 35).
    var subcategories: SubcategoryIndex {
        if let cached = subcategoryCache, cached.version == version { return cached.index }
        let index = SubcategoryIndex(budget: budget ?? [:])
        subcategoryCache = (version, index)
        return index
    }
    @ObservationIgnored private var subcategoryCache: (version: Int, index: SubcategoryIndex)?
    /// The open budget's file name, for settings kept per budget on this device (the container's path can move).
    /// What this device remembers a budget by (its folded groups, its getting-started steps).
    var budgetKey: String? { identity.map { BudgetStore.key(forDatabase: $0) } }

    /// Every budget's database has the same file name inside a folder of its own, so the folder
    /// names the budget; a database kept loose is named by its file.
    nonisolated static func key(forDatabase path: String) -> String {
        // Said to be a file, so the path isn't looked up on disk to find out: pages ask for this
        // key every time they're drawn.
        let url = URL(fileURLWithPath: path, isDirectory: false)
        let folder = url.deletingLastPathComponent().lastPathComponent
        return url.lastPathComponent == "budget.sqlite3" && !folder.isEmpty && folder != "/" ? folder : url.lastPathComponent
    }
    var monthFirst: Bool { budget?.text("dateFormat") == "mdy" }

    func start() { enqueue(showBusy: false) { try await $0.start() } }

    /// Returning to the app (or pulling to refresh): enter schedules that came due and pick up changes from sync.
    func foreground(force: Bool = false) {
        guard budget != nil, force || Date().timeIntervalSince(lastForeground) > 30 else { return }
        lastForeground = Date()
        // Android's "Enter scheduled transactions automatically", on by default.
        let enterSchedules = UserDefaults.standard.object(forKey: "automaticSchedules") as? Bool ?? true
        enqueue(showBusy: false, quiet: true) { repository in
            if enterSchedules, let entered = try await repository.applyDueSchedules() { return entered }
            return try await repository.refresh()
        }
    }

    /// Runs `operation` after every change queued before it, then publishes what it returns.
    func enqueue(showBusy: Bool = true, quiet: Bool = false,
                 _ operation: @escaping @Sendable (BudgetRepository) async throws -> BudgetSnapshot?,
                 then: (@MainActor () -> Void)? = nil) {
        Task { @MainActor in
            do {
                try await perform(showBusy: showBusy) { repository in ((), try await operation(repository)) }
                then?()
            } catch is ReviewDeclined {
                // Later or Cancel at its review: nothing was saved. Said so, with Try again, as on
                // Android and the desktop (a sheet that sends through `perform` says so itself).
                self.notSaved(Declined(operation: operation, then: then))
            } catch {
                if !quiet { self.error = Self.readable(error) }
            }
        }
    }

    /// A change declined at its review, as `enqueue` was given it: what Try again makes again.
    private struct Declined {
        var operation: @Sendable (BudgetRepository) async throws -> BudgetSnapshot?
        var then: (@MainActor () -> Void)?
    }
    /// Review 5: the change declined at its review, kept for its message's Try again.
    @ObservationIgnored private var declined = DeclinedChanges<Declined>()
    /// What a declined change's Try again holds to: nothing saved since, on the same budget.
    private var declineMark: AnyHashable { AnyHashable([AnyHashable(edits), AnyHashable(pageOwner)]) }

    /// Says a change declined at its review wasn't saved, with Try again, which makes it again.
    private func notSaved(_ change: Declined) {
        let number = declined.decline(change, mark: declineMark)
        showToast(String(localized: "Not saved. Your change is still here to try again."),
                  action: ToastAction(label: String(localized: "Try again")) { [weak self] in self?.tryAgain(number) })
    }

    /// The message's Try again: makes the declined change numbered `number` again, to be reviewed
    /// again. Nothing for an older message, once tried, or once something else was saved since (an
    /// Undo made again then would take back another change).
    func tryAgain(_ number: Int) {
        guard let change = declined.take(number, mark: declineMark) else { return }
        enqueue(change.operation, then: change.then)
    }

    static let conflictMessage = String(localized: "Your budget changed while saving, from sync or another device. The latest version is shown; make the change again if it's still needed.")

    /// Like `enqueue`, but returns the operation's result (or throws its error) to the caller.
    /// The snapshot it returns, if any, is published first.
    @discardableResult
    func perform<T: Sendable>(showBusy: Bool = true,
                              _ operation: @escaping @Sendable (BudgetRepository) async throws -> (T, BudgetSnapshot?)) async throws -> T {
        let previous = tail
        pending += 1
        if showBusy { busy = true }
        let repository = repository
        let task = Task { @MainActor () async throws -> T in
            await previous?.value
            defer {
                pending -= 1
                if pending == 0 { busy = false }
                loading = false
            }
            do {
                let before = revision
                let (value, snapshot) = try await reviewing(repository) { try await operation(repository) }
                if let snapshot {
                    publish(snapshot)
                    if snapshot.edited {
                        edits += 1
                        retireUndo()
                    }
                    // Only a new saved revision is a change worth syncing; reloads and month changes aren't.
                    if snapshot.revision != before { changed() }
                }
                return value
            } catch let conflict as BudgetRepository.Conflict {
                publish(conflict.snapshot)
                throw AppError(conflict.message ?? Self.conflictMessage)
            }
        }
        // Later changes wait for this one whether it succeeds or not.
        tail = Task { _ = try? await task.value }
        return try await task.value
    }

    /// Runs `operation`. An edit, Undo or Redo it makes that needs the person's approval
    /// (EditReview.swift) is shown to them; approved, it's made with the review's key, and asked
    /// again if that review went stale; declined, nothing is saved and `ReviewDeclined` is thrown
    /// (a sheet that sent it stays open, with the change).
    private func reviewing<T: Sendable>(_ repository: BudgetRepository,
                                        _ operation: () async throws -> (T, BudgetSnapshot?)) async throws -> (T, BudgetSnapshot?) {
        do {
            return try await operation()
        } catch var needed as BudgetRepository.ReviewNeeded {
            // Only edits that return nothing of their own are held for review.
            guard let unit = () as? T else {
                _ = await repository.release()
                throw needed
            }
            while true {
                let answer = await review(needed.review)
                guard answer == .approve else {
                    publish(await repository.release())
                    throw ReviewDeclined(answer: answer)
                }
                do {
                    return (unit, try await repository.approve(needed.review.text("previewKey")))
                } catch let again as BudgetRepository.ReviewNeeded {
                    needed = again
                }
            }
        }
    }

    /// Shows a review (EditReview.swift) over whatever is on screen and waits for the answer.
    /// Tests answer it themselves (`answerReview`).
    @ObservationIgnored var answerReview: (@MainActor (JSON) async -> EditReviewAnswer)?
    func review(_ review: JSON) async -> EditReviewAnswer {
        if let answerReview { return await answerReview(review) }
        // A budget the old sync keeps waits for the account's move before the newer format.
        let status = try? await Task.detached(priority: .userInitiated) { try NativeCore.service("cloud_status") }.value
        let oldSync = status.map { EditReview.oldSync($0, budget: budgetKey ?? "") } ?? false
        return await EditReviewPresenter.ask(review, budgetName: budget?.text("name") ?? "", currency: currency,
                                             monthFirst: monthFirst, oldSync: oldSync)
    }

    /// Sheet teardown waits for its already queued save before clearing recovery.
    func afterPending(_ action: @escaping @MainActor () -> Void) {
        enqueue(showBusy: false, quiet: true, { _ in nil }, then: action)
    }

    /// Reloads the open budget from storage, after a change made outside the edit queue.
    func reload() { enqueue(showBusy: false, quiet: true) { try await $0.load() } }

    /// A storage, account, sync, bank or assistant service (`urbudget-services`), off the main thread.
    /// With `changesBudget`, it runs in the edit queue with the open budget's revision as
    /// `expectedToken`, and the budget reloads afterwards, so it never commits over a newer change.
    func service(_ method: String, _ params: JSON = [:], changesBudget: Bool = false) async throws -> JSON {
        guard changesBudget else {
            return try await Task.detached(priority: .userInitiated) { try NativeCore.service(method, params) }.value
        }
        return try await perform { repository in try await repository.commitService(method, params) }
    }

    /// A bank connection's or brokerage's import, in the edit queue. One that needs the person's
    /// approval (F05) shows its review first: approved, it's made with the review's key; declined,
    /// nothing is saved and `ReviewDeclined` is thrown.
    func importService(_ method: String, _ params: JSON) async throws {
        try await perform { repository in ((), try await repository.importService(method, params)) }
    }

    /// Called after every change this app commits; sync hooks in here.
    @ObservationIgnored var onChange: (@MainActor () -> Void)?
    private func changed() { onChange?() }

    /// Service errors start with a code ("CONFLICT: …"); people see the sentence after it.
    nonisolated static func readable(_ error: Error) -> String {
        let message = error.localizedDescription
        if let range = message.range(of: #"^[A-Z_]{3,}: "#, options: .regularExpression) {
            return String(message[range.upperBound...])
        }
        return message
    }

    private func publish(_ snapshot: BudgetSnapshot) {
        // An edit, an undo or a change from sync moves what's on screen to its new place (a row
        // in or out, a figure rolling, a notice going) rather than snapping. The budget's first
        // showing, another budget and another month just show: they're a new page, not a change
        // to this one (Budget brings another month in itself).
        let change = budget != nil && snapshot.budget != nil && snapshot.identity == identity && snapshot.month == month && !snapshot.replaced
        if change {
            withAnimation(.snappy) { take(snapshot) }
        } else {
            take(snapshot)
        }
    }

    private func take(_ snapshot: BudgetSnapshot) {
        if snapshot.replaced && snapshot.identity == identity { generation += 1 }
        // Another budget has a history of its own: Undo on a message from this one would take
        // back a change there.
        if snapshot.identity != identity { retireUndo(all: true) }
        // A change declined at its review was for this budget as it was.
        if snapshot.identity != identity || snapshot.replaced { declined.forget() }
        identity = snapshot.identity
        // What pages kept of the last budget (or of this one before it was replaced) goes before
        // anything of this one is drawn.
        PageKeep.shared.follow(snapshot.budget == nil ? nil : pageOwner)
        if snapshot.version != version { budget = snapshot.budget }
        summary = snapshot.summary
        calculationError = snapshot.calculationError
        month = snapshot.month
        version = snapshot.version
        revision = snapshot.revision
        undoAvailable = snapshot.undoAvailable
        redoAvailable = snapshot.redoAvailable
        loading = false
    }

    /// `undo`: the message is for the change just saved, and offers to take it back. Show it once
    /// that change is saved (in its `then`, or after awaiting it), as every caller does: it's
    /// marked with the count as it stands, and a change saved later takes its Undo away.
    func showToast(_ message: String, undo: Bool = false, action: ToastAction? = nil, offer: ToastAction? = nil) {
        // The same words again replace the ones showing rather than stand twice.
        var shown = toasts.filter { $0.message != message }
        // Undo takes back the budget's last change, so once a newer change offers it, an older
        // message's Undo would take back the wrong one.
        if undo { for index in shown.indices { shown[index].undo = false } }
        shown.append(Toast(message: message, undo: undo, edit: edits, action: action, offer: offer))
        toasts = Array(shown.suffix(Toast.most))
    }

    /// Messages shown for an earlier change (or all of them, when the budget is another one) keep
    /// their words and stop offering Undo: it would take back a change they don't name. Most
    /// changes show no message of their own, so this can't wait for the next message.
    private func retireUndo(all: Bool = false) {
        guard toasts.contains(where: { $0.undo && (all || $0.edit < edits) }) else { return }
        toasts = toasts.map { shown in
            var toast = shown
            if all || toast.edit < edits { toast.undo = false }
            return toast
        }
    }

    func dismissToast(_ id: Toast.ID) {
        toasts.removeAll { $0.id == id }
    }

    // MARK: Library and history

    func createBudget(name: String, currency: String, sample: Bool = false, template: String? = nil,
                      adjust: (@Sendable (inout JSON) -> Void)? = nil, then: (@MainActor () -> Void)? = nil) {
        enqueue({ try await $0.create(name: name, currency: currency, sample: sample, template: template, adjust: adjust) }, then: then)
    }

    func importBudget(_ data: Data) { enqueue { try await $0.importBudget(data) } }
    func importAsNewBudget(_ data: Data, then: (@MainActor () -> Void)? = nil) { enqueue({ try await $0.importAsNew(data) }, then: then) }
    func selectMonth(_ month: String) { enqueue(showBusy: false) { try await $0.selectMonth(month) } }
    func undo() { enqueue { try await $0.undo() } }
    func redo() { enqueue { try await $0.redo() } }
    func openBudget(id: String) { enqueue { try await $0.open(id: id) } }
    func listBudgets() async throws -> [JSON] { try await repository.listBudgets() }
    func deleteBudget(id: String) async throws -> [JSON] {
        try await perform { repository in
            let entries = try await repository.deleteBudget(id: id)
            return (entries, try await repository.load())
        }
    }
    func exportData() async throws -> Data { try await repository.exportData() }

    // MARK: Changes

    func edit(then: (@MainActor () -> Void)? = nil, _ transform: @escaping @Sendable (inout JSON) throws -> Void) {
        enqueue({ try await $0.edit(transform) }, then: then)
    }

    func runCommand(_ method: String, _ params: JSON, then: (@MainActor () -> Void)? = nil) {
        enqueue({ try await $0.command(method, params) }, then: then)
    }

    /// A budget workflow (assign, move money, quick assign, bulk edits…) in the shared engine.
    func workflow(_ action: JSON, then: (@MainActor () -> Void)? = nil) {
        runCommand("workflow", ["action": action], then: then)
    }

    /// Merges edited fields into a record. With `original`, refuses when the record changed since an editor opened it.
    func upsert(_ collection: String, _ record: JSON, original: JSON? = nil, then: (@MainActor () -> Void)? = nil) {
        edit(then: then) { budget in
            if let original { try BudgetRepository.verify(budget, collection, original) }
            try budget.upsertRecord(collection, record)
        }
    }

    func upsertMany(_ collection: String, _ records: [JSON], then: (@MainActor () -> Void)? = nil) {
        edit(then: then) { budget in for record in records { try budget.upsertRecord(collection, record) } }
    }

    // MARK: Awaited changes
    // Sheets await these, so they close and confirm only once the change is saved; if it fails
    // they stay open with the person's input and the error.

    func editing(_ transform: @escaping @Sendable (inout JSON) throws -> Void) async throws {
        try await perform { ((), try await $0.edit(transform)) }
    }

    func committing(_ method: String, _ params: JSON, original: (collection: String, record: JSON)? = nil) async throws {
        try await perform { ((), try await $0.command(method, params, original: original)) }
    }

    /// Engine commands each on the last one's result, saved as one change (one undo). With
    /// `original`, refused when that record changed since an editor opened it.
    func committing(_ commands: [(String, JSON)], original: (collection: String, record: JSON)? = nil) async throws {
        guard !commands.isEmpty else { return }
        try await perform { ((), try await $0.commands(commands, original: original)) }
    }

    /// What an account's close, reopen or type change touches beyond the account, as lines to say
    /// first (`accountUpdatePreview`, EditReview.impactLines). Empty when it touches nothing else,
    /// for any other edit, or when it can't be read (the edit then goes as before).
    func accountImpact(_ change: JSON) async -> [String] {
        guard change.has("archived") || change.has("accountType"), let budget else { return [] }
        guard let impact = try? await query("accountUpdatePreview", change) else { return [] }
        return EditReview.impactLines(impact, budget: budget)
    }

    func committingWorkflow(_ action: JSON) async throws {
        try await committing("workflow", ["action": action])
    }

    func upserting(_ collection: String, _ record: JSON, original: JSON? = nil) async throws {
        try await editing { budget in
            if let original { try BudgetRepository.verify(budget, collection, original) }
            try budget.upsertRecord(collection, record)
        }
    }

    func removing(_ collection: String, id: String) async throws {
        try await editing { try $0.removeRecord(collection, id: id) }
    }

    func remove(_ collection: String, id: String, then: (@MainActor () -> Void)? = nil) {
        edit(then: then) { try $0.removeRecord(collection, id: id) }
    }

    func assign(category: String, amount: Int64, then: (@MainActor () -> Void)? = nil) {
        workflow(["type": "assignAmount", "month": .string(month), "categoryId": .string(category), "amount": .int(amount)], then: then)
    }

    /// Saves a new or edited transaction. An edit is refused if sync changed it since `original` was opened.
    func saveTransaction(_ record: JSON, original: JSON? = nil) async throws {
        var patch = record
        if patch.text("id").isEmpty { patch["id"] = .string(UUID().uuidString.lowercased()) }
        for (key, fallback) in [("memo", JSON.string("")), ("status", "uncleared"), ("transferAccountId", .null), ("transferStatus", .null), ("splits", .array([]))]
            where !patch.has(key) { patch[key] = fallback }
        let params: JSON = ["transaction": patch, "through": .string(Dates.today)]
        let guarded = original.map { (collection: "transactions", record: $0) }
        try await committing("saveTransaction", params, original: guarded)
    }

    /// A new transaction that repeats, as the desktop saves one: its schedule from the transaction's
    /// date and, when that date has come, the transaction itself entered with the schedule moved on.
    func saveRepeating(schedule: JSON, entered: JSON?) async throws {
        let id = schedule.text("id")
        let commands: [(String, JSON)] = entered.map { entered in
            [("saveTransaction", ["transaction": entered, "through": .string(Dates.today)]),
             ("applySchedules", ["through": .string(entered.text("date")), "selected": .string(id), "skip": true])]
        } ?? []
        try await perform { ((), try await $0.edit({ try $0.upsertRecord("schedules", schedule) }, then: commands)) }
    }

    func saveAccount(id: String? = nil, name: String, kind: String, openingBalance: Int64, accountType: String?, note: String = "", netWorth: Bool = true,
                     creditLimit: Int64? = nil) async throws {
        let recordId = id ?? UUID().uuidString.lowercased()
        let trimmed = name.trimmingCharacters(in: .whitespaces)
        try await editing { budget in
            let existing = budget.row("accounts", id: recordId)
            var record: JSON = ["id": .string(recordId), "name": .string(trimmed), "kind": .string(kind),
                                "openingBalance": .int(openingBalance), "archived": .bool(existing?.flag("archived") ?? false)]
            if let accountType { record["accountType"] = .string(accountType) }
            if let creditLimit { record["creditLimit"] = .int(creditLimit) }
            if !note.isEmpty || existing?.has("note") == true { record["note"] = .string(note) }
            if !netWorth || existing?.has("netWorth") == true { record["netWorth"] = .bool(netWorth) }
            try budget.upsertRecord("accounts", record)
            // A credit card gets its payment category, as on the desktop.
            if kind == "credit" && !budget.rows("categories").contains(where: { $0.text("paymentAccountId") == recordId }) {
                try budget.upsertRecord("categories", ["id": .string(UUID().uuidString.lowercased()), "name": .string(trimmed),
                                                       "group": "Credit Card Payments", "target": 0, "paymentAccountId": .string(recordId)])
            }
        }
    }

    /// Adds a category at the end of its group and returns its id.
    @discardableResult
    func saveCategory(name: String, group: String) async throws -> String {
        let id = UUID().uuidString.lowercased()
        try await upserting("categories", ["id": .string(id), "name": .string(name.trimmingCharacters(in: .whitespaces)),
                                           "group": .string(group.trimmingCharacters(in: .whitespaces)), "target": 0])
        return id
    }

    func saveTarget(category: String, goal: JSON?, amount: Int64) async throws {
        try await editing { budget in
            var rows = budget["categories"].array
            guard let index = rows.firstIndex(where: { $0.text("id") == category }) else { throw AppError(String(localized: "Category not found.")) }
            if let goal { rows[index]["goal"] = goal; rows[index]["target"] = .int(amount) }
            else { rows[index].remove("goal"); rows[index]["target"] = 0 }
            budget["categories"] = .array(rows)
        }
    }

    // MARK: Reads

    /// Methods the engine answers from `params` alone.
    private nonisolated static let budgetFree: Set<String> = ["loanProjection", "loanPaymentByDate", "importYnab", "importYnabFiles", "decodeStatement"]

    /// A read (reports, exports, an import's preview), or a dry run of a changing method (`workflow`,
    /// `reconcile`), which replies `{ summary, transactions }` and saves nothing. It runs on the
    /// store's copy of the budget, beside the edit queue, at the revision that's shown: if the store
    /// has moved past it (sync), the app catches up first and asks again, so an answer is never of
    /// another budget than the one on screen.
    func query(_ method: String, _ params: JSON = [:]) async throws -> JSON {
        if Self.budgetFree.contains(method) {
            return try await Task.detached(priority: .userInitiated) { try NativeCore.engine(method, params: params) }.value
        }
        guard budget != nil else { throw AppError(String(localized: "Create or import a budget first.")) }
        func ask(_ revision: String) async throws -> JSON {
            try await Task.detached(priority: .userInitiated) {
                try NativeCore.service("query_budget", ["method": .string(method), "params": params, "expectedToken": .string(revision)])
            }.value
        }
        do {
            return try await ask(revision)
        } catch let error as AppError where error.message.contains("CONFLICT") {
            let shown = identity
            try await perform(showBusy: false) { ((), try await $0.load()) }
            guard identity == shown else { throw error }
            return try await ask(revision)
        }
    }
}
