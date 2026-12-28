import Foundation
import Observation
import SwiftUI

/// What the screens draw: one committed budget, its month's figures, and the history flags.
struct BudgetSnapshot: Sendable {
    var authoringLimit: Int64 = 0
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

    /// A change that needs the person's approval (EditReview.swift): it replied with its review,
    /// and nothing was saved. `review` is what they see; the repository keeps the request, to be
    /// sent again with the review's key (`approve`) or let go (`release`).
    struct ReviewNeeded: Error { var review: JSON }
    /// The change waiting on its review: the call and its request as sent, the budget it was
    /// made on, and its as-of day (its month binds the review).
    private struct Held {
        var method: String
        var request: JSON
        var base: JSON
        var asOf: String
    }
    private var held: Held?
    /// Rows dated ahead already sent to Scheduled on a return: one the engine keeps in the
    /// register isn't sent at every return.
    private var askedAhead: Set<String> = []

    /// The light copy: no transaction `source` and no `sourceExport`, which stay in the store. It
    /// never goes back as a whole budget: edits send commands, and replies patch it.
    private var current: JSON?
    private var token = ""
    private var isNew = true
    private var identity: String?
    private var authoringLimit: Int64 = 0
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

    /// The store refused a revision it has moved past (code `CONFLICT`).
    private static func isConflict(_ error: Error) -> Bool { error.serviceCode == "CONFLICT" }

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

    func loadAfterSync(from: String, to: String) throws -> BudgetSnapshot {
        guard let base = current, token == from else { return try load() }
        let reply = try NativeCore.service("load_budget", ["light": true, "sinceToken": .string(from)])
        if !reply.has("editResult"), reply.has("budget") {
            adopt(reply, budget: reply["budget"])
        } else if reply.text("databasePath") == identity, let change = Self.receive(reply, from: from, to: to) {
            adopt(reply, budget: change.apply(to: base))
        } else {
            return try load()
        }
        return snapshot()
    }

    /// A cheap probe when the app returns: reloads only when the revision changed (sync, schedules).
    func refresh() throws -> BudgetSnapshot? {
        guard started else { return nil }
        let status = try NativeCore.service("native_budget_status")
        if status.text("token") == token { return nil }
        return try load()
    }

    /// Enters scheduled transactions that have come due, and moves rows dated ahead (entered by
    /// hand, from another device or an older build) to Scheduled, as the desktop does on focus:
    /// one edit Undo takes back. Nil when nothing changed. Not with no budget open, nor while a
    /// recovery file waits to be put back (an edit, even one that saves nothing, lets it go).
    /// It's upkeep: a refusal (sync moved on, a newer cloud copy waits) posts nothing, and the
    /// next return tries again.
    func applyDueSchedules() -> BudgetSnapshot? {
        guard started, !isNew, let base = current else { return nil }
        let today = Dates.today
        let ahead = base.rows("transactions").filter { ScheduleActions.scheduledAhead($0, today: today) && !askedAhead.contains($0.text("id")) }
        let due = base.rows("schedules").contains { !$0.flag("paused") && !$0.text("nextDate").isEmpty && $0.text("nextDate") <= today }
        guard due || !ahead.isEmpty, (try? NativeCore.service("read_recovery"))?.isNull == true else { return nil }
        let before = token
        // Saving one row ahead with today as its `through` moves every such row (the engine's
        // `schedule_future`); then what's due is entered.
        var steps: [JSON] = ahead.first.map { [["method": "saveTransaction", "params": ["transaction": $0, "through": .string(today)]]] } ?? []
        steps.append(["method": "applySchedules", "params": ["through": .string(today)]])
        let sent = try? send("edit_budget", ["steps": .array(steps)], base: base, asOf: today)
        // One needing a review isn't asked on return: it waits for an edit of the person's own.
        held = nil
        guard let sent else { return nil }
        askedAhead.formUnion(ahead.map { $0.text("id") })
        return token != before ? sent.snapshot : nil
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

    /// A JSON backup replaces the open budget (`restore_budget`): the store keeps a verified backup
    /// of it first, and the restore is one change Undo takes back. This is the one place a whole
    /// budget is sent: it comes from the file, complete, never from the light copy.
    func importBudget(_ data: Data) throws -> BudgetSnapshot {
        let budget = try Self.backup(data)
        // The restore checks the budget before anything is written.
        let restore = { [self] in try NativeCore.service("restore_budget", ["budget": budget, "expectedToken": .string(token), "light": true]) }
        let reply: JSON
        do {
            reply = try restore()
        } catch where Self.isConflict(error) {
            // Sync committed first. Once more over what's stored now, as an edit goes again.
            let fresh = try load()
            do { reply = try restore() } catch { throw Conflict(snapshot: fresh, message: Self.isConflict(error) ? nil : error.localizedDescription) }
        }
        adopt(reply, budget: reply["budget"])
        var snapshot = snapshot()
        snapshot.replaced = true
        snapshot.edited = true
        return snapshot
    }

    /// A JSON backup as a budget of its own in the library, which then opens (or fills a new, empty library).
    func importAsNew(_ data: Data) throws -> BudgetSnapshot {
        let budget = try Self.backup(data)
        let id = try NativeCore.service("create_budget", ["budget": budget, "restoreCopy": true]).string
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

    /// One edit, run in the store. `steps` builds it from a budget, or gives none for no change.
    /// When the budget changed underneath just before (sync saving what it downloaded), nothing of
    /// the edit was saved, and it's built again on that version, once, so an editor's `original`
    /// check still refuses a record that changed since it opened. Only a second refusal reaches the
    /// person.
    private func submit(_ steps: (JSON) throws -> [JSON]) throws -> BudgetSnapshot {
        held = nil
        guard let base = current else { throw AppError(Self.noBudget) }
        let plan = try steps(base)
        if plan.isEmpty { return snapshot() }
        let asOf = Dates.today
        do {
            return try send("edit_budget", ["steps": .array(plan)], base: base, asOf: asOf).snapshot
        } catch where Self.isConflict(error) {
            let fresh = try load()
            do {
                guard let stored = current else { throw AppError(Self.noBudget) }
                let again = try steps(stored)
                if again.isEmpty { return fresh }
                // Saved from here: `send` makes nothing of a saved edit that could read as a failure.
                return try send("edit_budget", ["steps": .array(again)], base: stored, asOf: asOf).snapshot
            } catch let review as ReviewNeeded {
                throw review
            } catch {
                throw Conflict(snapshot: fresh, message: Self.isConflict(error) ? nil : error.localizedDescription)
            }
        }
    }

    /// Sends a change at the revision held, for the shown month, seen on `asOf` (so day rules,
    /// such as a loan minimum past due, are right at once): an edit (`edit_budget`), Undo, Redo,
    /// the recovery file's change, or a service that saves as an edit does (a bank or brokerage
    /// import, the assistant's changes). Its reply patches `base`. One that needs the person's
    /// approval replies with its review and saves nothing: the request is held, to be sent again
    /// with the review's key (`approve`).
    private func send(_ method: String, _ params: JSON, base: JSON, asOf: String) throws -> (reply: JSON, snapshot: BudgetSnapshot) {
        var request = params
        if ["edit_budget", "undo_budget", "redo_budget", "restore_recovery"].contains(method), !request.has("requestId") {
            request["requestId"] = .string(UUID().uuidString)
        }
        if !request.has("expectedToken") { request["expectedToken"] = .string(token) }
        request["month"] = .string(month)
        request["asOfMonth"] = .string(String(asOf.prefix(7)))
        request["asOfDate"] = .string(asOf)
        request["light"] = true
        let reply = try NativeCore.service(method, request)
        if reply["review"].isObject {
            held = Held(method: method, request: request, base: base, asOf: asOf)
            throw ReviewNeeded(review: reply["review"])
        }
        return (reply, applied(base, reply, asOf: asOf))
    }

    /// Saves the change the recovery file keeps (an edit that couldn't be saved) as one edit Undo
    /// takes back, and the file goes (`restore_recovery`); one that touches reconciled entries is
    /// reviewed first, as any edit is. Without a file nothing changes. One kept on an older
    /// revision is refused with the store's message, and stays to be exported.
    func restoreRecovery() throws -> BudgetSnapshot {
        held = nil
        let asOf = Dates.today
        var fresh: BudgetSnapshot?
        while true {
            guard let base = current else { throw AppError(Self.noBudget) }
            do {
                return try send("restore_recovery", [:], base: base, asOf: asOf).snapshot
            } catch where Self.isConflict(error) {
                // Sync committed first: once more over what's stored now, as an edit goes again.
                if let fresh { throw Conflict(snapshot: fresh, message: error.localizedDescription) }
                fresh = try load()
            }
        }
    }

    /// Sends the held change again with the key of the review the person approved. A review gone
    /// stale (the budget or the change moved on) comes back as the new review, to be asked again;
    /// a budget that changed underneath is a conflict, as for any edit.
    func approve(_ key: String) throws -> (reply: JSON, snapshot: BudgetSnapshot) {
        guard let edit = held else { return (.null, snapshot()) }
        held = nil
        var request = edit.request
        request["approval"] = ["previewKey": .string(key)]
        do {
            return try send(edit.method, request, base: edit.base, asOf: edit.asOf)
        } catch where Self.isConflict(error) {
            throw Conflict(snapshot: try load())
        }
    }

    /// Lets the held edit go: nothing was saved. The budget as this repository has it, which a
    /// conflict met on the way may have brought up to date.
    func release() -> BudgetSnapshot {
        held = nil
        return snapshot()
    }

    enum SavedChange {
        case snapshot(JSON)
        case patch(JSON)
        case unchanged

        func apply(to base: JSON) -> JSON {
            switch self {
            case .snapshot(let budget): return budget
            case .patch(let patch): return BudgetPatch.apply(patch, to: base)
            case .unchanged: return base
            }
        }
    }

    static func receive(_ reply: JSON, from: String, to: String) -> SavedChange? {
        let patch = reply["patch"]
        let rows = patch["transactions"]
        guard from != to, from.split(separator: ":").first == to.split(separator: ":").first,
              reply["token"] == .string(to), reply["editResult"]["kind"] == .string("patch"),
              patch.object.count == 1, !rows.has("order"),
              case .array(let upsert) = rows["upsert"], case .array(let deleted) = rows["delete"],
              upsert.allSatisfy({ if case .string = $0["id"] { return true }; return false }),
              deleted.allSatisfy({ if case .string = $0 { return true }; return false }) else { return nil }
        return decodeEdit(reply, expected: from)
    }

    /// Nil means the saved revision must be read back before adopting the token.
    static func decodeEdit(_ reply: JSON, expected: String) -> SavedChange? {
        guard case let .string(token) = reply["token"], !token.isEmpty else { return nil }
        let result = reply["editResult"]
        let patch = reply["patch"]
        if reply.has("editResult") {
            guard result["version"] == .int(1) else { return nil }
            switch result["kind"] {
            case .string("snapshot"):
                guard reply["budget"].isObject, !result.has("baseToken"),
                      !reply.has("patch") || (patch.isObject && patch.object.isEmpty) else { return nil }
                return .snapshot(reply["budget"])
            case .string("patch"), .string("unchanged"):
                guard !reply.has("budget"), patch.isObject, !expected.isEmpty,
                      result["baseToken"] == .string(expected) else { return nil }
                if result["kind"] == .string("unchanged") {
                    guard token == expected, patch.object.isEmpty else { return nil }
                }
            default: return nil
            }
        } else {
            if reply["budget"].isObject { return .snapshot(reply["budget"]) }
            if !patch.isObject && token != expected { return nil }
        }
        return patch.object.isEmpty ? .unchanged : .patch(patch)
    }

    /// The edit is saved, and `reply` says what it changed. Nothing here may read as a failed edit:
    /// the screen would stay on the budget from before it, and trying again would make it twice.
    private func applied(_ base: JSON, _ reply: JSON, asOf: String) -> BudgetSnapshot {
        // A step that changed nothing, or an undo with nothing to take back, saves nothing and
        // keeps the revision.
        guard let change = Self.decodeEdit(reply, expected: token) else {
            if let fresh = try? load() { return fresh }
            token = ""
            return snapshot()
        }
        let saved = reply.text("token") != token
        token = reply.text("token")
        isNew = reply["isNew"].bool
        if !reply.text("databasePath").isEmpty { identity = reply.text("databasePath") }
        undoAvailable = reply["undoAvailable"].bool
        redoAvailable = reply["redoAvailable"].bool
        switch change {
        case .unchanged: break
        case .patch, .snapshot:
            let next = change.apply(to: base)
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
        do {
            // A protected change (F05) replies with its review first; nothing moved.
            return try send(method, [:], base: base, asOf: Dates.today).snapshot
        } catch where Self.isConflict(error) {
            throw Conflict(snapshot: try load())
        }
    }

    /// A service that saves as an edit does (bank and brokerage imports, the assistant's notes,
    /// cards and their Undo): at the revision held unless it names the one its screen showed,
    /// and its reply patches the budget. One that needs the person's approval replies with its
    /// review and saves nothing (`send`).
    func edit(_ method: String, _ params: JSON) throws -> (JSON, BudgetSnapshot) {
        held = nil
        guard let base = current else { throw AppError(Self.noBudget) }
        do {
            let (reply, snapshot) = try send(method, params, base: base, asOf: Dates.today)
            return (reply, snapshot)
        } catch where Self.isConflict(error) {
            throw Conflict(snapshot: try load())
        }
    }

    /// A service that saves to the open budget outside the edit path (a backup file restored, a
    /// YNAB import, Fresh Start), at the revision held. The budget is read again only when the
    /// reply's envelope says the call changed it, and as replaced whole when it says so.
    func saving(_ method: String, _ params: JSON) throws -> (JSON, BudgetSnapshot) {
        var request = params
        if !request.has("expectedToken") && !token.isEmpty { request["expectedToken"] = .string(token) }
        do {
            let (value, budget) = try NativeCore.call(method, request)
            // A test's answer has no envelope: read again, as anything might have changed.
            guard budget?.changed ?? true else { return (value, snapshot()) }
            var snapshot = try load()
            snapshot.replaced = budget?.replaced ?? false
            snapshot.edited = true
            return (value, snapshot)
        } catch where Self.isConflict(error) {
            throw Conflict(snapshot: try load())
        }
    }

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
        if reply.has("authoringLimit") { authoringLimit = reply["authoringLimit"].int }
        else if identity != path { authoringLimit = 0 }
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
        snapshot.authoringLimit = authoringLimit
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
    // Mirror the local authoring floor without hiding content from an upgraded device.
    private(set) var authoringLimit: Int64 = 0
    private var writableSchema: Int64 { max(authoringLimit, budget?["schemaVersion"].int ?? 0) }
    var supportsPlans: Bool { writableSchema >= 3 }
    var supportsDeposits: Bool { writableSchema >= 5 }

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
            if enterSchedules, let entered = await repository.applyDueSchedules() { return entered }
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
                if !quiet { self.error = error.localizedDescription }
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
            // A change held for review gives back nothing of its own, or its reply (`edit`).
            guard () is T || T.self == JSON.self else {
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
                    let (reply, snapshot) = try await repository.approve(needed.review.text("previewKey"))
                    guard let value = (() as? T) ?? (reply as? T) else { throw needed }
                    return (value, snapshot)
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
        return await EditReviewPresenter.ask(review, currency: currency, monthFirst: monthFirst)
    }

    /// Sheet teardown waits for its already queued save before clearing recovery.
    func afterPending(_ action: @escaping @MainActor () -> Void) {
        enqueue(showBusy: false, quiet: true, { _ in nil }, then: action)
    }

    /// Reloads the open budget from storage, after a change made outside the edit queue.
    func reloadAfterSync(_ report: JSON, library: JSON) {
        let from = revision
        guard let to = syncRefreshRevision(report, library: library, from: from) else { reload(); return }
        enqueue(showBusy: false, quiet: true) { try await $0.loadAfterSync(from: from, to: to) }
    }

    func reload() { enqueue(showBusy: false, quiet: true) { try await $0.load() } }

    /// A storage, account, sync, bank or assistant service (`urbudget-services`), off the main
    /// thread, beside the edit queue.
    func service(_ method: String, _ params: JSON = [:]) async throws -> JSON {
        try await Task.detached(priority: .userInitiated) { try NativeCore.service(method, params) }.value
    }

    /// A service that saves as an edit does (bank and brokerage imports, the assistant's notes,
    /// cards and their Undo), in the edit queue: its reply patches the budget, and is returned.
    /// One that needs the person's approval (F05) shows its review first: approved, it's made
    /// with the review's key; declined, nothing is saved and `ReviewDeclined` is thrown.
    @discardableResult
    func edit(_ method: String, _ params: JSON = [:]) async throws -> JSON {
        try await perform { repository in try await repository.edit(method, params) }
    }

    /// A service that saves outside the edit path (a backup file restored, a YNAB import), in
    /// the edit queue with the open budget's revision as `expectedToken`, so it never commits over
    /// a newer change. The budget is read again when the reply says it changed.
    @discardableResult
    func saving(_ method: String, _ params: JSON = [:]) async throws -> JSON {
        try await perform { repository in try await repository.saving(method, params) }
    }

    /// Called after every change this app commits; sync hooks in here.
    @ObservationIgnored weak var accessCoordinator: SyncCoordinator?
    var openAccess: SharedEntry? { accessCoordinator?.shared.open(identity) }
    var viewOnly: Bool { openAccess?.canWrite == false }
    var accessExplanation: String { String(localized: "You can view this budget, but not change it. Its owner can make you an editor.") }
    @discardableResult func requireEditAccess() -> Bool {
        if viewOnly { showToast(accessExplanation); return false }
        return true
    }
    @ObservationIgnored var onChange: (@MainActor () -> Void)?
    private func changed() { onChange?() }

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
        authoringLimit = snapshot.authoringLimit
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
    /// Puts back the changes an edit couldn't save (the recovery file), as one edit Undo takes back.
    func restoreRecovery() async throws { try await perform { ((), try await $0.restoreRecovery()) } }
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

    func runCommand(_ method: String, _ params: JSON, then: (@MainActor () -> Void)? = nil) {
        enqueue({ try await $0.command(method, params) }, then: then)
    }

    /// A budget workflow (assign, move money, quick assign, bulk edits…) in the shared engine.
    func workflow(_ action: JSON, then: (@MainActor () -> Void)? = nil) {
        runCommand("workflow", ["action": action], then: then)
    }

    /// Workflows each on the last one's result, saved as one change (one undo).
    func workflows(_ actions: [JSON], then: (@MainActor () -> Void)? = nil) {
        guard !actions.isEmpty else { return }
        let steps: [(String, JSON)] = actions.map { ("workflow", ["action": $0]) }
        enqueue({ repository in try await repository.commands(steps) }, then: then)
    }

    // MARK: Awaited changes
    // Sheets await these, so they close and confirm only once the change is saved; if it fails
    // they stay open with the person's input and the error.

    /// An engine command; with `original`, refused when that record changed since an editor opened it.
    func committing(_ method: String, _ params: JSON, original: (collection: String, record: JSON)? = nil) async throws {
        guard !viewOnly else { throw AppError(accessExplanation) }
        try await perform { ((), try await $0.command(method, params, original: original)) }
    }

    /// Engine commands each on the last one's result, saved as one change (one undo). With
    /// `original`, refused when that record changed since an editor opened it.
    func committing(_ commands: [(String, JSON)], original: (collection: String, record: JSON)? = nil) async throws {
        guard !viewOnly else { throw AppError(accessExplanation) }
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

    /// With `original`, refused when that record changed since an editor opened it.
    func committingWorkflow(_ action: JSON, original: (collection: String, record: JSON)? = nil) async throws {
        try await committing("workflow", ["action": action], original: original)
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
        var params: JSON = ["transaction": patch, "through": .string(Dates.today)]
        if let original, original.text("id") == patch.text("id") {
            let existing = original.object
            let fields = patch.object.filter { $0.key == "id" || existing[$0.key] != $0.value }
            params["transaction"] = .object(fields)
            params["removeFields"] = .array(existing.keys.filter { !patch.has($0) }.sorted().map(JSON.string))
        }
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
        try await committing([("workflow", ["action": ScheduleActions.save(schedule)])] + commands)
    }

    /// Adds a category at the end of its group and returns its id. The engine trims and checks
    /// the name and group.
    @discardableResult
    func saveCategory(name: String, group: String) async throws -> String {
        let id = UUID().uuidString.lowercased()
        try await committingWorkflow(CategoryActions.save(id: id, name: name, group: group))
        return id
    }

    // MARK: Reads

    /// A read (reports, exports, an import's preview), or a dry run of a changing method (`workflow`,
    /// `reconcile`), which replies `{ summary, transactions }` and saves nothing. It runs on the
    /// store's copy of the budget, beside the edit queue, at the revision that's shown: if the store
    /// has moved past it (sync), the app catches up first and asks again, so an answer is never of
    /// another budget than the one on screen.
    func query(_ method: String, _ params: JSON = [:]) async throws -> JSON {
        try await reading { revision in
            try NativeCore.service("query_budget", ["method": .string(method), "params": params, "expectedToken": .string(revision)])
        }
    }

    /// The month-by-month plan (Core/Plan.swift) with `edits` in it, and the steps that save them.
    /// Nothing is saved.
    func plan(from: String, to: String, spending: String = "targets", edits: [JSON] = []) async throws -> Plan {
        let today = Dates.today
        return try await reading { revision in
            Plan(try NativeCore.service("budget_plan", ["today": .string(today), "from": .string(from), "to": .string(to), "spending": .string(spending),
                                                        "edits": .array(edits), "expectedToken": .string(revision)]))
        }
    }

    /// The budget accounts' forecast through `through`, of the budget with `steps` made in it, and
    /// from `from` (a day up to today) what came in and went out each day.
    func forecastDays(from: String?, through: String, steps: [JSON]) async throws -> ReportForecastData {
        var params: JSON = ["today": .string(Dates.today), "through": .string(through), "accountIds": []]
        if let from { params["from"] = .string(from) }
        return try await reading { [params] revision in
            var ask: JSON = ["method": "forecast", "params": params, "expectedToken": .string(revision)]
            if !steps.isEmpty { ask["steps"] = .array(steps) }
            return ReportMath.parseForecast(try NativeCore.service("query_budget", ask))
        }
    }

    /// `read` at the revision on screen, off the main thread; once more after the app has caught up
    /// where the store had moved past it.
    private func reading<T: Sendable>(_ read: @escaping @Sendable (_ revision: String) throws -> T) async throws -> T {
        guard budget != nil else { throw AppError(String(localized: "Create or import a budget first.")) }
        func ask(_ revision: String) async throws -> T {
            try await Task.detached(priority: .userInitiated) { try read(revision) }.value
        }
        do {
            return try await ask(revision)
        } catch let error as AppError where error.code == "CONFLICT" {
            let shown = identity
            try await perform(showBusy: false) { ((), try await $0.load()) }
            guard identity == shown else { throw error }
            return try await ask(revision)
        }
    }
}

/// A category's own fields as the engine's `saveCategory` workflow changes them (workflows.rs):
/// only what's given changes. A new id needs a name and group and goes last in its group, as
/// does one moved to another group; `hidden: false` and an empty note remove them.
enum CategoryActions {
    static func save(id: String, name: String? = nil, group: String? = nil, hidden: Bool? = nil, note: String? = nil) -> JSON {
        var action: JSON = ["type": "saveCategory", "id": .string(id)]
        if let name { action["name"] = .string(name) }
        if let group { action["group"] = .string(group) }
        if let hidden { action["hidden"] = .bool(hidden) }
        if let note { action["note"] = .string(note) }
        return action
    }
}

/// A schedule as the engine's schedule workflows change it (schedule_edits.rs).
enum ScheduleActions {
    /// The editor's record, merged by id into the stored one (fields it doesn't name stay), or added.
    static func save(_ schedule: JSON) -> JSON { ["type": "saveSchedule", "schedule": schedule] }
    static func paused(id: String, _ paused: Bool) -> JSON { ["type": "setSchedulePaused", "id": .string(id), "paused": .bool(paused)] }
    static func delete(id: String) -> JSON { ["type": "deleteSchedule", "id": .string(id)] }

    /// Whether `t` is a scheduled transaction rather than one in the register, the desktop's line
    /// (`scheduledAhead`, desktop/src/types.ts): dated after today, not yet cleared on any side,
    /// entered by hand rather than from a bank, and not a loan's own charge or interest. The
    /// engine's `schedule_future` (schedules.rs) moves such rows to Scheduled.
    static func scheduledAhead(_ t: JSON, today: String) -> Bool {
        let id = t.text("id")
        func uncleared(_ row: JSON) -> Bool { row.text("transferStatus", "uncleared") == "uncleared" }
        return t.text("date") > today && !t.flag("hasImportSource") && !t.has("source") && !t.has("bankImportIds")
            && !["scheduled:", "loan-interest:", "loan-charge:"].contains { id.hasPrefix($0) }
            && !t.has("loanCharge") && t["loanInterest"] != true
            && t.text("status") == "uncleared" && uncleared(t)
            && t.rows("splits").allSatisfy { !$0.has("loanCharge") && ($0.text("transferAccountId").isEmpty || uncleared($0)) }
    }
}
