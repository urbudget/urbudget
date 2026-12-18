import Foundation
import Observation

// The register on the shared matcher (Search UrBudget, Request 57; register-contract.md sections
// 1 and 3). The engine's matcher decides which receipts and which of their lines a register's
// filters match; the register keeps its own rows, order and account side, and narrows by the ids
// it was opened on (search's temporary view, the assistant's list). desktop/src/useRegisterMatch.ts
// is the same on the desktop.

/// The register's filters as the matcher reads them, or nil when there's nothing to match (every row).
enum RegisterMatchQuery {
    static func make(_ filter: RegisterIndex.Filter) -> RegisterQuery? {
        // The dates as the register worked them out on its local day: a preset already rolled on.
        let dated = !filter.from.isEmpty || !filter.through.isEmpty
        let state = SavedViews.State(account: filter.account, search: filter.search, status: filter.status, flag: filter.flag,
                                     category: filter.category, preset: dated ? "custom" : "all", from: filter.from, through: filter.through,
                                     minimum: filter.minimum, maximum: filter.maximum, order: filter.order, subcategory: filter.subcategory)
        var query = SavedViews.query(of: state)
        query.terms += filter.terms
        return query.isEmpty ? nil : query
    }
}

/// The matcher's answer for one query on one prepared revision: which receipts and schedules
/// matched, and on which lines. Compared by the answer it is (its query, side, day and revision),
/// never by its contents, so a register's filter keys on it cheaply.
final class RegisterMatched: Hashable, Sendable {
    /// Empty while nothing is read yet (`pending`).
    let key: String
    /// The store's revision the index was prepared from (`BudgetStore.revision`).
    let revision: String
    let receipts: Set<String>
    /// Receipts that matched on some of their lines only: those lines' ordinals (split indexes).
    let lines: [String: [Int]]
    let schedules: Set<String>
    let count: Int

    /// Nothing read yet: no row is shown as a match.
    static let pending = RegisterMatched(key: "", revision: "", receipts: [], lines: [:], schedules: [], count: 0)
    var isPending: Bool { key.isEmpty }

    init(key: String, revision: String, receipts: Set<String>, lines: [String: [Int]], schedules: Set<String>, count: Int) {
        self.key = key; self.revision = revision; self.receipts = receipts; self.lines = lines; self.schedules = schedules; self.count = count
    }

    convenience init(key: String, prepared: RegisterPrepared, matches: RegisterMatches) {
        var receipts = Set<String>(minimumCapacity: matches.members.count)
        var lines: [String: [Int]] = [:]
        for index in matches.members where prepared.ids.indices.contains(index) {
            let id = prepared.ids[index]
            receipts.insert(id)
            if let ordinals = matches.lines[index] { lines[id] = ordinals }
        }
        let schedules = Set(matches.scheduleMembers.compactMap { prepared.schedules.indices.contains($0) ? prepared.schedules[$0] : nil })
        self.init(key: key, revision: prepared.revision, receipts: receipts, lines: lines, schedules: schedules, count: matches.count)
    }

    static func key(_ query: RegisterQuery, account: String, today: String, revision: String) -> String {
        "\(CanonicalJSON.string(query.json))|\(account)|\(today)|\(revision)"
    }

    static func == (a: RegisterMatched, b: RegisterMatched) -> Bool { a.key == b.key }
    func hash(into hasher: inout Hasher) { hasher.combine(key) }
}

/// How a register's matches stand (register-contract.md section 1).
enum RegisterMatchState: Equatable {
    /// Nothing to match, or no matcher to ask: the register's own filter answers.
    case off
    /// The first index isn't ready: no row is shown as a match.
    case loading
    case ready
    /// An edit changed the budget since these were read: rows stay, but amounts that depend on
    /// the set, bulk actions and export wait for the refreshed matches.
    case stale
}

/// The open budget's index on the matcher, prepared once per revision and shared by every
/// register on screen. The revision before stays open until the next is in hand (a register
/// keeps reading it meanwhile), then goes; another budget lets them all go.
@MainActor final class RegisterIndexes {
    static let shared = RegisterIndexes(service: EngineRegisterMatcher())

    let service: RegisterMatcherService
    private var owner: String?
    private var current: RegisterPrepared?
    private var previous: String?
    private var preparing: [String: Task<RegisterPrepared, Error>] = [:]

    init(service: RegisterMatcherService) { self.service = service }

    /// The index of `revision` (the store's token), prepared if it isn't yet.
    func prepared(owner: String?, revision: String) async throws -> RegisterPrepared {
        if owner != self.owner { releaseAll(); self.owner = owner }
        if let current, current.revision == revision { return current }
        let task: Task<RegisterPrepared, Error>
        if let running = preparing[revision] {
            task = running
        } else {
            let service = service
            task = Task.detached(priority: .userInitiated) { try service.prepare(expectedToken: revision) }
            preparing[revision] = task
        }
        defer { preparing[revision] = nil }
        let prepared = try await task.value
        guard owner == self.owner else {
            release([prepared.handle])
            throw CancellationError()
        }
        if let current, current.handle == prepared.handle { return prepared }
        // Kept: this one and the one before it. Older ones go.
        if let previous { release([previous]) }
        previous = current?.handle
        current = prepared
        return prepared
    }

    /// The engine no longer has `handle` (`REGISTER_NO_INDEX:`): the next ask prepares again.
    func forget(_ handle: String) {
        if current?.handle == handle { current = nil }
        if previous == handle { previous = nil }
    }

    /// The budget closed or changed hands: every index goes.
    func releaseAll() {
        current = nil
        previous = nil
        preparing = [:]
        let service = service
        Task.detached(priority: .utility) { try? service.releaseAll() }
    }

    private func release(_ handles: [String]) {
        let service = service
        Task.detached(priority: .utility) { for handle in handles { try? service.release(handle: handle) } }
    }
}

/// One register's matches: asked again each time its query, side, day or the budget's revision
/// changes; the last answer stands until the next arrives.
@MainActor @Observable final class RegisterMatch {
    private(set) var answer: RegisterMatched?
    /// The matcher couldn't be asked (an engine without it, or a query it refused): the register's
    /// own filter answers, as before the shared matcher.
    private(set) var unavailable = false
    @ObservationIgnored private var asked: String?
    @ObservationIgnored private var task: Task<Void, Never>?
    @ObservationIgnored let indexes: RegisterIndexes

    init(indexes: RegisterIndexes = .shared) { self.indexes = indexes }

    func state(_ query: RegisterQuery?, revision: String) -> RegisterMatchState {
        guard query != nil, !unavailable else { return .off }
        guard let answer else { return .loading }
        return answer.revision == revision ? .ready : .stale
    }

    /// What the register's filter carries: nil for its own filter, `pending` while loading.
    func matched(_ query: RegisterQuery?) -> RegisterMatched? {
        guard query != nil, !unavailable else { return nil }
        return answer ?? .pending
    }

    func ask(_ query: RegisterQuery?, account: String, today: String, owner: String?, revision: String) {
        guard let query, !unavailable else {
            task?.cancel()
            asked = nil
            return
        }
        let key = RegisterMatched.key(query, account: account, today: today, revision: revision)
        guard key != asked else { return }
        asked = key
        task?.cancel()
        let indexes = indexes
        task = Task { [weak self] in
            for attempt in 0..<2 {
                var handle: String?
                do {
                    let prepared = try await indexes.prepared(owner: owner, revision: revision)
                    handle = prepared.handle
                    try Task.checkCancellation()
                    let service = indexes.service
                    let matched = try await Task.detached(priority: .userInitiated) {
                        let matches = try service.query(handle: prepared.handle, query: query, account: account, today: today)
                        return RegisterMatched(key: key, prepared: prepared, matches: matches)
                    }.value
                    try Task.checkCancellation()
                    self?.answer = matched
                    return
                } catch is CancellationError {
                    return
                } catch {
                    switch RegisterMatcherFailure(error) {
                    case .noIndex where attempt == 0:
                        // Released or evicted: prepared again, once.
                        if let handle { indexes.forget(handle) }
                        continue
                    case .stale:
                        // The budget moved on as it was read: its new revision asks again.
                        self?.asked = nil
                        return
                    default:
                        self?.unavailable = true
                        return
                    }
                }
            }
        }
    }
}
