import Foundation
import Observation
import UIKit
import BackgroundTasks
import Network

/// Encrypted sync while the app is open, as Android's MainActivity runs it: shortly after each
/// change, when the app comes to the foreground, and every thirty seconds. One attempt at a time;
/// only when signed in (a locked account still reconciles the catalog, and a pass for an account
/// still on protocol 1 syncs nothing and says why, or syncs once it was moved on another
/// device); targeted revisions refresh the open budget.
@MainActor @Observable
final class SyncCoordinator {
    /// The latest account and sync status (`cloud_status`), for badges and the sync screen.
    private(set) var status: JSON?
    private let passes = SyncPasses()
    var syncing: Bool { passes.running }
    /// Set once a sync has lasted a moment, and cleared as it ends. Most passes are over in a
    /// fraction of a second, every thirty while the app is open: a status line or spinner that
    /// showed each of them would blink on its own every half minute.
    private(set) var showsSyncing = false
    private(set) var pending = false
    /// A sync code the phone's own Camera opened the app with (`urbudget://…`), until Account &
    /// sync has acted on it.
    var scannedLink: String?
    var heldInvitation: HeldInvitation?
    /// The library's budgets shared with others.
    private(set) var shared: [SharedEntry] = []
    private(set) var hasSavedWork = false
    private(set) var hasLibrary = false
    @ObservationIgnored private var refreshNumber = 0

    @ObservationIgnored private weak var store: BudgetStore?
    @ObservationIgnored private var listener: Task<Void, Never>?
    @ObservationIgnored private var periodic: Task<Void, Never>?
    @ObservationIgnored private var monitor: NWPathMonitor?
    @ObservationIgnored private var background: Task<Void, Never>?
    @ObservationIgnored private var backgroundID: UIBackgroundTaskIdentifier = .invalid
    @ObservationIgnored private var consumedReport: JSON?
    @ObservationIgnored private var lastAttempt = Date.distantPast
    private var isV2: Bool { status?["sync"]["protocol"].int == 2 }

    static let automaticKey = "automaticSync"
    static var automatic: Bool { UserDefaults.standard.object(forKey: automaticKey) as? Bool ?? true }

    func attach(_ store: BudgetStore) {
        self.store = store
        store.accessCoordinator = self
        store.onChange = { [weak self] in
            // A sync reload also changes the displayed revision: what waits to upload is what
            // the library says is pending. The commit itself wakes the engine's sync.
            guard let self, self.isV2 else { return }
            self.pending = true
            Task { [weak self] in
                guard let list = try? await self?.store?.service("library_snapshot") else { return }
                self?.pending = list.rows("entries").contains { $0.flag("pending") }
            }
        }
    }

    var signedIn: Bool { !(status?.text("email").isEmpty ?? true) }
    var unlocked: Bool { status?["sync"]["unlocked"].bool ?? false }
    /// The last sync attempt's report, if any.
    var lastReport: JSON? { status?["sync"]["last"].isObject == true ? status?["sync"]["last"] : nil }
    var conflicts: Int { lastReport?.rows("budgets").count { ["error", "update_app", "recovery", "subscription_required"].contains($0.text("state")) } ?? 0 }
    /// Where sync stands, in the order the app says it.
    enum Standing { case paused, syncing, attention, idle, offline, waiting, onDevice, synced }

    var standing: Standing {
        Self.standing(unlocked: unlocked, enabled: status?["sync"]["enabled"].bool == true, syncing: showsSyncing, pending: pending, report: lastReport)
    }

    nonisolated static func standing(unlocked: Bool, enabled: Bool, syncing: Bool, pending: Bool, report: JSON?) -> Standing {
        if !unlocked && (enabled || report != nil) { return .paused }
        if syncing { return .syncing }
        let states = report?.rows("budgets").map { $0.text("state") } ?? []
        if states.contains(where: { ["error", "update_app", "recovery", "subscription_required"].contains($0) }) { return .attention }
        guard let report else { return .idle }
        if report.text("state") == "offline" { return .offline }
        if report.text("state") == "waiting" || states.contains("queued") { return .waiting }
        if states.contains(where: { ["paused", "locked", "signed_out"].contains($0) }) { return .paused }
        if report.text("state") != "ok" { return .attention }
        if pending || states.contains("waiting") { return .waiting }
        if states.isEmpty || states.contains("local_only") { return .onDevice }
        return .synced
    }

    var statusLabel: String {
        switch standing {
        case .paused: return String(localized: "Sync paused")
        case .syncing: return String(localized: "Syncing…")
        case .attention: return String(localized: "Sync needs you")
        case .idle: return String(localized: "Sync")
        case .offline: return String(localized: "Offline")
        case .waiting: return String(localized: "Waiting to sync")
        case .onDevice: return String(localized: "Saved on device")
        case .synced: return String(localized: "Synced")
        }
    }

    /// Sync is stopped until the person does something: the ⋯ button carries a dot for it on every tab.
    var needsYou: Bool { signedIn && [.paused, .attention].contains(standing) }

    /// The symbol beside sync's line in the ⋯ menu.
    var statusSymbol: String {
        guard signedIn else { return "icloud" }
        switch standing {
        case .paused: return "pause.circle"
        case .attention: return "exclamationmark.icloud"
        case .syncing, .waiting: return "arrow.triangle.2.circlepath.icloud"
        case .offline: return "icloud.slash"
        case .synced: return "checkmark.icloud"
        case .idle, .onDevice: return "icloud"
        }
    }

    private func adoptLibrary(_ library: JSON) {
        let entries = SharedEntry.all(library)
        if entries != shared { shared = entries }
        hasSavedWork = library.flag("hasSavedWork")
        hasLibrary = !library.rows("entries").isEmpty || !library.flag("firstRun", true)
        pending = library.rows("entries").contains { $0.flag("pending") }
    }

    func refreshStatus() async {
        refreshNumber += 1
        let ticket = refreshNumber
        let next = try? await store?.service("cloud_status")
        if let library = try? await store?.service("library_snapshot"), ticket == refreshNumber {
            if let next {
                if let heldInvitation, heldInvitation.account != next.text("email") { self.heldInvitation = nil }
                status = next
            }
            adoptLibrary(library)
            // A lock or sign-out closes the native file outside a sync pass.
            // Invalidate the screen and its widget copy even with no new report.
            if let store, store.identity != nil, library.has("activeId"), library["activeId"].isNull {
                store.reload()
            }
            // A headless BGTask may have completed before the foreground coordinator started.
            if let store, let report = lastReport, report != consumedReport {
                consumedReport = report
                if syncInvalidatesActive(report, library: library, identity: store.identity, revision: store.revision) { store.reloadAfterSync(report, library: library) }
            }
        }
    }

    // A bounded native wait never occupies the main actor or the edit queue.
    private nonisolated static func nextWake() async -> Bool? {
        await withCheckedContinuation { continuation in
            DispatchQueue.global(qos: .utility).async {
                let result = try? NativeCore.service("sync_wait")
                continuation.resume(returning: result?.flag("wake"))
            }
        }
    }

    /// Foreground notifications and a separate repair timer share the same sync entry point.
    func start() {
        guard periodic == nil else { return }
        let monitor = NWPathMonitor()
        monitor.pathUpdateHandler = { [weak self] path in
            if path.status == .satisfied { Task { @MainActor in
                guard let self, Date().timeIntervalSince(self.lastAttempt) >= 5 else { return }
                await self.syncAutomatically()
            } }
        }
        monitor.start(queue: DispatchQueue(label: "app.urbudget.sync-connectivity"))
        self.monitor = monitor
        listener = Task { [weak self] in
            while !Task.isCancelled {
                if Self.automatic, self?.isV2 == true, self?.signedIn == true {
                    guard let due = await Self.nextWake() else {
                        // Only bridge errors retry here. A normal timeout re-enters the wait immediately.
                        try? await Task.sleep(for: .seconds(2))
                        continue
                    }
                    if due, !Task.isCancelled, Self.automatic { await self?.syncAutomatically() }
                } else {
                    try? await Task.sleep(for: .seconds(1))
                }
            }
        }
        periodic = Task { [weak self] in
            while !Task.isCancelled {
                await self?.syncAutomatically()
                try? await Task.sleep(for: .seconds(30))
            }
        }
    }

    func stop() {
        listener?.cancel()
        listener = nil
        Task { [weak self] in _ = try? await self?.store?.service("sync_stop_wait") }
        periodic?.cancel()
        periodic = nil
        monitor?.cancel()
        monitor = nil
    }

    /// Keeps the app running until the pass under way, and one more for what still waits, are
    /// over. The OS may end this grant at any time. Pending native work survives the process.
    func enterBackground() {
        stop()
        SyncBackground.schedule(eligible: syncBackgroundEligible(status ?? [:]))
        guard Self.automatic, background == nil else { return }
        backgroundID = UIApplication.shared.beginBackgroundTask(withName: "Finish budget sync") { [weak self] in
            self?.finishBackground()
        }
        background = Task { [weak self] in
            await self?.finishPasses()
            // Ended early, by the OS: that gave the grant back, and there may be a new one by now.
            guard !Task.isCancelled else { return }
            self?.finishBackground()
        }
    }

    private func finishPasses() async {
        await passes.finish(pending: { pending }, sync: { await syncAutomatically() })
    }

    private func finishBackground() {
        background?.cancel()
        background = nil
        if backgroundID != .invalid {
            UIApplication.shared.endBackgroundTask(backgroundID)
            backgroundID = .invalid
        }
    }

    /// A library change was saved (it can be metadata only): the engine's sync hears of it.
    /// Ordinary saves signal inside SQLite.
    func syncSoon() {
        guard isV2 else { return }
        pending = true
        Task { [weak self] in _ = try? await self?.store?.service("sync_signal") }
    }

    func syncAutomatically() async {
        await refreshStatus()
        guard Self.automatic, signedIn else { return }
        _ = try? await syncNow(automatic: true)
    }

    /// One sync of every tracked budget. Returns the report; the open budget reloads if it changed.
    @discardableResult
    func syncNow(automatic: Bool = false) async throws -> JSON {
        guard let store, !syncing else { return lastReport ?? [:] }
        passes.begin()
        lastAttempt = Date()
        let shows = Task { [weak self] in
            guard (try? await Task.sleep(for: .milliseconds(600))) != nil, let self, self.syncing else { return }
            self.showsSyncing = true
        }
        defer {
            shows.cancel()
            showsSyncing = false
            passes.end()
        }
        let report: JSON
        do { report = try await store.service("sync_now", ["automatic": .bool(automatic)]) }
        catch { await refreshStatus(); throw error }
        refreshNumber += 1
        let ticket = refreshNumber
        let library = try await store.service("library_snapshot")
        if ticket == refreshNumber { adoptLibrary(library) }
        consumedReport = report
        if syncInvalidatesActive(report, library: library, identity: store.identity, revision: store.revision) { store.reloadAfterSync(report, library: library) }
        await refreshStatus()
        return report
    }
}

/// Whether a sync pass is running, and a way to wait for it: a pass asked for meanwhile doesn't
/// start (`SyncCoordinator.syncNow`), so its caller learns nothing of when the running one is over.
@MainActor @Observable
final class SyncPasses {
    private(set) var running = false
    @ObservationIgnored private var waiting: [CheckedContinuation<Void, Never>] = []

    func begin() { running = true }

    func end() {
        running = false
        let waited = waiting
        waiting = []
        waited.forEach { $0.resume() }
    }

    /// The last work before the app is suspended. With no pass running, one pass. Otherwise the
    /// running pass to its end, then another only if something still waits to upload.
    func finish(pending: () -> Bool, sync: () async -> Void) async {
        if running {
            while running { await withCheckedContinuation { waiting.append($0) } }
            guard pending(), !Task.isCancelled else { return }
        }
        await sync()
    }
}

/// Registered at launch, so a system wake can reconcile the account without a visible editor.
@MainActor
enum SyncBackground {
    static let identifier = "app.urbudget.account-sync"

    static func register() {
        BGTaskScheduler.shared.register(forTaskWithIdentifier: identifier, using: nil) { task in
            Task { @MainActor in handle(task) }
        }
    }

    static func schedule(eligible: Bool) {
        guard SyncCoordinator.automatic, eligible else { BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: identifier); return }
        let request = BGAppRefreshTaskRequest(identifier: identifier)
        request.earliestBeginDate = Date(timeIntervalSinceNow: 15 * 60)
        // A request may already be queued. The native outbox remains the source of pending work.
        try? BGTaskScheduler.shared.submit(request)
    }

    private static func handle(_ task: BGTask) {
        let completion = SyncBackgroundCompletion(task)
        let work = Task {
            guard SyncCoordinator.automatic else { completion.finish(true); return }
            guard UIApplication.shared.isProtectedDataAvailable else { completion.finish(false); return }
            let result = await Task.detached(priority: .utility) { () -> (success: Bool, eligible: Bool) in
                do {
                    try NativeCore.initialize(directory: BudgetRepository.directory())
                    let status = try NativeCore.service("cloud_status")
                    guard syncBackgroundEligible(status) else { return (true, false) }
                    let report = try NativeCore.service("sync_now", ["automatic": true])
                    // The widgets draw what sync brought.
                    WidgetSync.refreshInBackground()
                    return (report.text("state") == "ok", true)
                } catch { return (false, true) }
            }.value
            if !Task.isCancelled { schedule(eligible: result.eligible) }
            completion.finish(result.success)
        }
        task.expirationHandler = {
            work.cancel()
            completion.finish(false)
        }
    }
}

/// Expiration must complete synchronously, even if the main actor is busy finishing a UI save.
private final class SyncBackgroundCompletion: @unchecked Sendable {
    private let task: BGTask
    private let lock = NSLock()
    private var completed = false
    init(_ task: BGTask) { self.task = task }
    func finish(_ success: Bool) {
        lock.lock()
        defer { lock.unlock() }
        guard !completed else { return }
        completed = true
        task.setTaskCompleted(success: success)
    }
}

/// Explicit opens, legacy reports, access changes and library switches need a snapshot.
func syncRefreshRevision(_ report: JSON, library: JSON, from: String) -> String? {
    let id = library.text("activeId")
    let to = report.rows("changedBudgets").first(where: { $0.text("id") == id })?.text("revision")
        ?? report.text("activeRevision")
    guard !id.isEmpty, from.hasPrefix(id + ":"), report.rows("accessChanges").isEmpty,
          to.hasPrefix(id + ":"), to != from else { return nil }
    return to
}

/// The UI may have switched budgets while awaiting the network. Resolve its identity on completion.
func syncInvalidatesActive(_ report: JSON, library: JSON, identity: String?, revision: String) -> Bool {
    let rows = library.rows("entries")
    let active = rows.first { $0.text("id") == library.text("activeId") }
    let activePath = active.map { $0.text("path") }.flatMap { $0.isEmpty ? nil : $0 }
    if activePath != identity { return true }
    if let id = active?.text("id"), report.rows("accessChanges").contains(where: { $0.text("id") == id }) { return true }
    guard report.has("changedBudgets") else { return report.flag("openChanged") }
    guard let id = rows.first(where: { $0.text("path") == identity })?.text("id") else { return false }
    let observed = report.text("activeRevision")
    if revision.hasPrefix(id + ":"), observed.hasPrefix(id + ":"), observed != revision { return true }
    return report.rows("changedBudgets").contains { $0.text("id") == id && ($0.text("revision").isEmpty || $0.text("revision") != revision) }
}

func syncBackgroundEligible(_ status: JSON) -> Bool {
    !status.text("email").isEmpty && status["sync"]["protocol"].int == 2 && status["sync"].flag("enabled")
}

/// A budget in the library shared with others, and whether this account may change it.
struct SharedEntry: Equatable {
    var id: String
    var path: String
    var canWrite: Bool
    var canManage = false
    var role = ""
    var accessRevision = ""

    static func all(_ library: JSON) -> [SharedEntry] {
        library.rows("entries").filter { !$0["access"].object.isEmpty }.map {
            SharedEntry(id: $0.text("id"), path: $0.text("path"), canWrite: $0["access"].flag("canWrite"),
                        canManage: $0["access"].flag("canManage"), role: $0["access"].text("role"),
                        accessRevision: $0["access"].text("accessRevision"))
        }
    }
}

extension [SharedEntry] {
    /// The open one. A budget is open under its path (`BudgetStore.identity`), never its library id.
    func open(_ identity: String?) -> SharedEntry? { first { !$0.path.isEmpty && $0.path == identity } }
}

/// An invitation accepted before sync was set up here: Account & sync finishes joining once it is.
/// It holds a secret, so it is only ever kept in memory.
struct HeldInvitation: Equatable {
    var account: String
    var code: String
    /// Finishing it failed once: it waits to be asked again instead of trying on and on.
    var failed = false
}
