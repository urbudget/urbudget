import XCTest
@testable import UrBudget

/// The iOS register on the shared matcher (Search UrBudget, Request 57; register-contract.md,
/// checks S01 and S02): the cross-client fixture through the engine's register reads, what the
/// register shows of an answer, and its loading, stale and failed states.
@MainActor
final class RegisterMatcherTests: XCTestCase {
    private static let fixture: JSON = {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .appendingPathComponent("../../shared/fixtures/search-register.json")
        return (try? JSON.parse(Data(contentsOf: url))) ?? [:]
    }()
    private var budget: JSON { Self.fixture["budget"] }

    /// Every line of a receipt on a register's side, as the fixture lists a whole match.
    private func allLines(_ t: JSON, account: String) -> [String] {
        let id = t.text("id"), splits = t.rows("splits")
        if !account.isEmpty, account != t.text("accountId"), t.text("transferAccountId") != account {
            return splits.indices.filter { splits[$0].text("transferAccountId") == account }.map { "\(id):\($0)" }
        }
        return splits.isEmpty ? ["\(id):0"] : splits.indices.map { "\(id):\($0)" }
    }

    func testTheSharedFixtureThroughTheEnginesRegisterReads() async throws {
        let fixture = Self.fixture
        XCTAssertEqual(fixture.text("format"), "urbudget-search-register")
        let repository = try await TestLibrary.repository()
        let snapshot = try await repository.importAsNew(Data(CanonicalJSON.string(budget).utf8))
        let matcher = EngineRegisterMatcher()
        let prepared = try matcher.prepare(expectedToken: snapshot.revision)
        defer { try? matcher.release(handle: prepared.handle) }
        XCTAssertEqual(prepared.revision, snapshot.revision)
        var transactions: [String: JSON] = [:]
        for t in budget.rows("transactions") { transactions[t.text("id")] = t }
        let cases = fixture["cases"].array
        XCTAssertGreaterThanOrEqual(cases.count, 50)
        for item in cases {
            let name = item.text("name"), account = item.text("account")
            let query = try XCTUnwrap(RegisterQuery(json: item["query"]), name)
            let matches = try matcher.query(handle: prepared.handle, query: query, account: account, today: fixture.text("today"))
            let expect = item["expect"]
            XCTAssertEqual(matches.count, Int(expect.long("count")), name)
            XCTAssertEqual(matches.receivingRows, Int(expect.long("receivingRows")), name)
            let matched = RegisterMatched(key: name, prepared: prepared, matches: matches)
            let hits = expect["hits"].array
            XCTAssertEqual(matched.receipts, Set(hits.map { $0.text("id") }), name)
            for hit in hits {
                let id = hit.text("id")
                let lines = matched.lines[id].map { $0.map { "\(id):\($0)" } } ?? allLines(transactions[id] ?? [:], account: account)
                XCTAssertEqual(lines, hit["lines"].array.map(\.string), "\(name): \(id)")
            }
            XCTAssertEqual(matched.schedules, Set(expect["schedules"].array.map { $0.text("id") }), name)
        }
    }

    func testRetainedRowsResolveAgainstTheirOwnSnapshotAndKeepTieOrder() throws {
        func base(_ b: JSON) -> RegisterBase {
            RegisterBase(index: RegisterIndex(budget: b, reads: .init()), account: "", budget: b, today: "2026-12-17")
        }
        let original = base(budget)
        let old = original.shown(.init(), schedules: []).sections.flatMap(\.lines)
        var next = budget
        var transactions = next.rows("transactions")
        transactions[0]["payee"] = "Edited payee"
        next["transactions"] = .array(transactions)
        let fresh = base(next).shown(.init(), schedules: []).sections.flatMap(\.lines)
        let retained = try XCTUnwrap(old.first { $0.id == "other" })
        let updated = try XCTUnwrap(fresh.first { $0.id == "other" })
        XCTAssertEqual(retained.formatted.payee, "Maple Market Express")
        XCTAssertEqual(updated.formatted.payee, "Edited payee")
        XCTAssertNotEqual(retained, updated)
        let oldest = original.shown(.init(order: "oldest"), schedules: []).sections.flatMap(\.lines)
        XCTAssertEqual(oldest.filter { $0.date == "2026-12-15" }.map(\.id), ["dinner", "hotel"])
    }

    func testReserveInSavingsShowsTheThirtyLegAlone() throws {
        let base = RegisterBase(index: RegisterIndex(budget: budget), account: "savings", budget: budget, today: "2026-12-17")
        // As the engine answers "Reserve" on Savings (the fixture's S02 case): the movement, its line 1.
        var filter = RegisterIndex.Filter(account: "savings", search: "Reserve")
        filter.matched = RegisterMatched(key: "reserve", revision: "r1", receipts: ["legs"], lines: ["legs": [1]], schedules: [], count: 1)
        let rows = base.shown(filter, schedules: []).sections.flatMap(\.lines)
        XCTAssertEqual(rows.map(\.id), ["legs"], "one movement")
        let receipt = try XCTUnwrap(rows.first)
        XCTAssertEqual(receipt.amount, 3000, "selection uses just the matched transfer leg")
        let leg = receipt.formatted
        XCTAssertEqual(leg.amount, 3000)
        XCTAssertEqual(leg.memo, "Reserve")
        XCTAssertEqual(leg.flag, "red")
        XCTAssertEqual(leg.cleared, "uncleared")
        XCTAssertEqual(leg.chips.count, 1)
        // Both legs matched: the movement of 50 as it is, with both.
        filter.matched = RegisterMatched(key: "both", revision: "r1", receipts: ["legs"], lines: [:], schedules: [], count: 1)
        let whole = try XCTUnwrap(base.shown(filter, schedules: []).sections.flatMap(\.lines).first).formatted
        XCTAssertEqual(whole.amount, 5000)
        XCTAssertEqual(whole.chips.count, 2)
        // On the sending side a match on one line keeps the receipt's amount and names the line.
        let checking = RegisterBase(index: RegisterIndex(budget: budget), account: "", budget: budget, today: "2026-12-17")
        filter = RegisterIndex.Filter(search: "apples")
        filter.matched = RegisterMatched(key: "apples", revision: "r1", receipts: ["mixed"], lines: ["mixed": [0]], schedules: [], count: 1)
        let mixed = try XCTUnwrap(checking.shown(filter, schedules: []).sections.flatMap(\.lines).first).formatted
        XCTAssertEqual(mixed.amount, -7240)
        XCTAssertEqual(mixed.chips.count, 2, "the matched line, then +1")
        XCTAssertEqual(mixed.chips.last?.text.contains("+1"), true)
    }

    func testTheMatcherDecidesAndIdsOnlyNarrow() {
        let index = RegisterIndex(budget: budget)
        var filter = RegisterIndex.Filter(search: "words only the matcher reads")
        filter.matched = RegisterMatched(key: "k", revision: "r1", receipts: ["mixed", "small", "other"], lines: [:], schedules: [], count: 3)
        XCTAssertEqual(Set(index.matching(filter).map(\.id)), ["mixed", "small", "other"])
        filter.scope = ["mixed", "gone"]
        XCTAssertEqual(index.matching(filter).map(\.id), ["mixed"], "ids win; the matcher only narrows within them")
        filter.scope = nil
        filter.account = "savings"
        XCTAssertTrue(index.matching(filter).isEmpty, "not on Savings")
        filter.account = ""
        filter.matched = .pending
        XCTAssertTrue(index.matching(filter).isEmpty, "no row is a match while the first answer is on its way")
        // Nothing to match: every row, still within the ids.
        filter.matched = nil
        XCTAssertEqual(index.matching(filter).count, budget.rows("transactions").count)
        filter.only = ["mixed", "small"]
        XCTAssertEqual(Set(index.matching(filter).map(\.id)), ["mixed", "small"])
        // Search's ids the budget no longer has are counted for the missing line.
        let base = RegisterBase(index: index, account: "", budget: budget, today: "2026-12-17")
        var listed = RegisterIndex.Filter()
        listed.scope = ["mixed", "gone", "also-gone"]
        XCTAssertEqual(base.shown(listed, schedules: []).missing, 2)
    }

    func testTheRegistersFiltersAsTheMatchersQuery() throws {
        XCTAssertNil(RegisterMatchQuery.make(RegisterIndex.Filter()), "no filters: every row, no matcher")
        XCTAssertNil(RegisterMatchQuery.make(RegisterIndex.Filter(order: "oldest")), "an order isn't a filter")
        let filter = RegisterIndex.Filter(account: "checking", status: "approval", category: NeedsCategory, flag: "__any",
                                          from: "", through: "2026-12-17", minimum: 2000, maximum: 5000, search: "maple")
        let query = try XCTUnwrap(RegisterMatchQuery.make(filter))
        XCTAssertEqual(query.text, "maple")
        XCTAssertEqual(query.terms, [.approval, .flag("any"), .categorization,
                                     .amount(op: ">=", value: 2000, scope: nil), .amount(op: "<=", value: 5000, scope: nil)])
        XCTAssertEqual(query.dates, RegisterDates(preset: "custom", to: "2026-12-17"))
        let status = try XCTUnwrap(RegisterMatchQuery.make(RegisterIndex.Filter(status: "notReconciled")))
        XCTAssertEqual(status.terms, [.status("unreconciled")])
    }

    func testLoadingReadyStaleAndOneIndexPerRevision() async throws {
        let engine = FakeMatcher()
        let indexes = RegisterIndexes(service: engine)
        let match = RegisterMatch(indexes: indexes)
        let query = RegisterQuery(text: "maple")
        XCTAssertEqual(match.state(nil, revision: "r1"), .off)
        XCTAssertNil(match.matched(nil))
        XCTAssertEqual(match.state(query, revision: "r1"), .loading)
        XCTAssertEqual(match.matched(query), .pending)

        match.ask(query, account: "", today: "2026-12-17", owner: "b1", revision: "r1")
        try await until { match.answer?.revision == "r1" }
        XCTAssertEqual(match.state(query, revision: "r1"), .ready)
        XCTAssertEqual(match.matched(query)?.receipts, ["t1"])
        // An edit: the answer stands, stale, until the new revision's arrives.
        XCTAssertEqual(match.state(query, revision: "r2"), .stale)

        // Another keystroke on the same revision reads the same index.
        match.ask(RegisterQuery(text: "maple m"), account: "", today: "2026-12-17", owner: "b1", revision: "r1")
        try await until { engine.queries.count == 2 }
        XCTAssertEqual(engine.prepares, ["r1"])

        // Each revision is prepared once; the one before stays until the next, then goes.
        match.ask(query, account: "", today: "2026-12-17", owner: "b1", revision: "r2")
        try await until { match.answer?.revision == "r2" }
        match.ask(query, account: "", today: "2026-12-17", owner: "b1", revision: "r3")
        try await until { match.answer?.revision == "r3" }
        try await until { engine.released == ["h1"] }
        XCTAssertEqual(engine.prepares, ["r1", "r2", "r3"])

        // A handle the engine let go is prepared again, once.
        engine.dropped = "h3"
        match.ask(RegisterQuery(text: "elm"), account: "", today: "2026-12-17", owner: "b1", revision: "r3")
        try await until { engine.prepares.count == 4 && match.answer?.key.contains("elm") == true }

        // Another budget: every index goes.
        match.ask(query, account: "", today: "2026-12-17", owner: "b2", revision: "s1")
        try await until { engine.releasedAll == 1 }
    }

    /// The engine couldn't answer: the register says why and shows no row as a match; asked
    /// again (Retry, or the next change), it reads the answer.
    func testAnEngineErrorIsShownAndAskingAgainRecovers() async throws {
        let engine = FakeMatcher()
        engine.unknown = true
        let match = RegisterMatch(indexes: RegisterIndexes(service: engine))
        let query = RegisterQuery(text: "maple")
        match.ask(query, account: "", today: "2026-12-17", owner: "b1", revision: "r1")
        try await until { match.failure != nil }
        XCTAssertEqual(match.state(query, revision: "r1"), .failed("Unknown native service command: register_prepare"))
        XCTAssertEqual(match.matched(query), .pending)
        XCTAssertEqual(match.state(nil, revision: "r1"), .off, "nothing to match still lists every row")
        engine.unknown = false
        match.ask(query, account: "", today: "2026-12-17", owner: "b1", revision: "r1")
        try await until { match.state(query, revision: "r1") == .ready }
        XCTAssertNil(match.failure)
    }

    /// Waits for the main actor's work to reach `condition`, for up to two seconds.
    private func until(_ condition: () -> Bool, file: StaticString = #filePath, line: UInt = #line) async throws {
        for _ in 0..<200 {
            if condition() { return }
            try await Task.sleep(for: .milliseconds(10))
        }
        XCTFail("timed out", file: file, line: line)
    }
}

/// The engine's register reads, as a test sets them up: a handle per prepare, `t1` matching.
private final class FakeMatcher: RegisterMatcherService, @unchecked Sendable {
    private let lock = NSLock()
    private var _prepares: [String] = [], _queries: [String] = [], _released: [String] = [], _releasedAll = 0
    private var _dropped: String?, _unknown = false
    var prepares: [String] { lock.withLock { _prepares } }
    var queries: [String] { lock.withLock { _queries } }
    var released: [String] { lock.withLock { _released } }
    var releasedAll: Int { lock.withLock { _releasedAll } }
    var dropped: String? { get { lock.withLock { _dropped } } set { lock.withLock { _dropped = newValue } } }
    var unknown: Bool { get { lock.withLock { _unknown } } set { lock.withLock { _unknown = newValue } } }

    struct Failure: LocalizedError { var errorDescription: String? }

    func prepare(expectedToken: String) throws -> RegisterPrepared {
        try lock.withLock {
            if _unknown { throw Failure(errorDescription: "Unknown native service command: register_prepare") }
            _prepares.append(expectedToken)
            return RegisterPrepared(handle: "h\(_prepares.count)", revision: expectedToken, count: 2, ids: ["t1", "t2"], schedules: [])
        }
    }

    func query(handle: String, query: RegisterQuery, account: String, today: String) throws -> RegisterMatches {
        try lock.withLock {
            if _dropped == handle { _dropped = nil; throw AppError(handle, code: "REGISTER_NO_INDEX") }
            _queries.append(query.text)
            return RegisterMatches(handle: handle, count: 1, members: [0])
        }
    }

    func release(handle: String) throws { lock.withLock { _released.append(handle) } }
    func releaseAll() throws { lock.withLock { _releasedAll += 1 } }
}
