import SwiftUI
import XCTest
@testable import UrBudget

/// Search UrBudget's release checks S01–S15 on iPhone and iPad (Request 57), the parts each check
/// asks of this app that earlier tests didn't run: through this app's own calls to the engine
/// (`EngineSearchService`, `EngineRegisterMatcher`), its routes, register and words, on the
/// review's synthetic budgets in the test library. Results are in
/// docs/plans/2026-12-17-search-review/reports/checks-ios.md.
@MainActor
final class SearchReleaseChecksTests: XCTestCase {
    private static func file(_ path: String) -> JSON {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../\(path)")
        return (try? JSON.parse(Data(contentsOf: url))) ?? [:]
    }
    private static let sample = file("docs/plans/2026-12-17-search-review/search-sample.json")
    private static let engineFixture = file("shared/fixtures/search-engine.json")["budget"]

    private let service = EngineSearchService()
    private let matcher = EngineRegisterMatcher()
    private var request: UInt64 = 0

    private func open(_ budget: JSON, scene: String = "release-checks", today: String = "2026-12-17", viewMonth: String = "2026-12",
                      language: String = "en") async throws -> (environment: SearchEnvironment, repository: BudgetRepository, snapshot: BudgetSnapshot) {
        let repository = try await TestLibrary.repository()
        let snapshot = try await repository.importAsNew(budget.data())
        let id = BudgetStore.key(forDatabase: try XCTUnwrap(snapshot.identity))
        let environment = SearchEnvironment(scene: scene, profile: "", budgetId: id, token: snapshot.revision, access: .open,
                                            language: language, hideAmounts: false, viewMonth: viewMonth, today: today)
        return (environment, repository, snapshot)
    }

    private func engineSession(_ environment: SearchEnvironment) async throws -> SearchOpened {
        let opened = try service.open(context: environment.context(handlers: SearchRoutes.handlerInfo), sources: nil, expectedToken: environment.token)
        guard environment.access.privateRows else { return opened }
        for _ in 0..<500 {
            if try ask(opened, environment, "").state(of: .budget) == .complete { return opened }
            try await Task.sleep(for: .milliseconds(20))
        }
        XCTFail("the budget source never became complete")
        return opened
    }

    private func ask(_ opened: SearchOpened, _ environment: SearchEnvironment, _ text: String, scope: SearchScope = .all,
                     filters: [SearchChip] = [], group: SearchGroupKind? = nil, pageSize: Int? = nil, cursor: String? = nil) throws -> SearchPageWire {
        request += 1
        var wire = SearchRequestWire(session: opened.session, request: request, text: text, scope: scope)
        wire.filters = filters
        wire.group = group
        wire.pageSize = pageSize
        wire.cursor = cursor
        return try service.query(context: environment.context(handlers: SearchRoutes.handlerInfo), request: wire)
    }

    private func hits(_ page: SearchPageWire) -> [SearchHit] { Array(page.best.map { [$0] } ?? []) + page.groups.flatMap(\.hits) }

    private func until(_ what: String = "", _ condition: () -> Bool, file: StaticString = #filePath, line: UInt = #line) async throws {
        for _ in 0..<1_000 {
            if condition() { return }
            try await Task.sleep(for: .milliseconds(10))
        }
        XCTFail("timed out \(what)", file: file, line: line)
    }

    /// The session's budget index is built (its pages say so), asking with no words meanwhile.
    private func ready(_ session: SearchSession, file: StaticString = #filePath, line: UInt = #line) async throws {
        session.loadingRetry = .milliseconds(20)
        try await until("ready", { session.page.map { $0.request == session.request && $0.state(of: .budget) == .complete } == true },
                        file: file, line: line)
    }

    /// The filter `TransactionsList` builds for a target (its `filter`), with the matcher's answer.
    private func registerFilter(_ target: RegisterTarget) -> RegisterIndex.Filter {
        var filter = RegisterIndex.Filter(account: target.account, status: target.status, category: target.category, flag: target.flag,
                                          from: target.from, through: target.through, search: target.search, only: Set(target.only),
                                          scope: target.scope.map(Set.init), subcategory: target.subcategory)
        if !target.chips.isEmpty { filter.terms = target.chips.compactMap(\.registerTerm) }
        return filter
    }

    /// What a register opened on `target` lists on `budget` at `revision`: its ids, through the matcher as the app asks it.
    private func registerIds(_ target: RegisterTarget, budget: JSON, revision: String, today: String = "2026-12-17") throws -> [String] {
        var filter = registerFilter(target)
        if let query = RegisterMatchQuery.make(filter) {
            let prepared = try matcher.prepare(expectedToken: revision)
            defer { try? matcher.release(handle: prepared.handle) }
            let matches = try matcher.query(handle: prepared.handle, query: query, account: target.account, today: today)
            filter.matched = RegisterMatched(key: "k", prepared: prepared, matches: matches)
        }
        let base = RegisterBase(index: RegisterIndex(budget: budget), account: target.account, budget: budget, today: today)
        return base.shown(filter, schedules: []).sections.flatMap(\.lines).map(\.id)
    }

    // MARK: S15 Cold open

    /// A service whose budget is still being read for its first `pages` answers.
    private final class LoadingFirst: SearchService, @unchecked Sendable {
        let inner: SearchService
        private let lock = NSLock()
        private var left: Int
        private(set) var asked = 0
        init(_ inner: SearchService, pages: Int) { self.inner = inner; left = pages }
        func open(context: SearchContextWire, sources: SearchClientSources?, expectedToken: String?) throws -> SearchOpened {
            var opened = try inner.open(context: context, sources: sources, expectedToken: expectedToken)
            opened.budget = .loading
            return opened
        }
        func query(context: SearchContextWire, request: SearchRequestWire) throws -> SearchPageWire {
            var page = try inner.query(context: context, request: request)
            let loading: Bool = lock.withLock { asked += 1; if left > 0 { left -= 1; return true }; return false }
            if loading {
                page.sources = [SearchSourceStatus(source: .budget, state: .loading)]
                page.best = nil
                page.groups = page.groups.filter { [.goTo, .learn].contains($0.kind) }
            }
            return page
        }
        func refresh(session: String, context: SearchContextWire, expectedToken: String?) throws -> SearchOpened {
            try inner.refresh(session: session, context: context, expectedToken: expectedToken)
        }
        func sources(session: String, sources: SearchClientSources) throws -> String { try inner.sources(session: session, sources: sources) }
        func resolve(session: String, context: SearchContextWire, destination: SearchDestinationWire) throws -> SearchResolved {
            try inner.resolve(session: session, context: context, destination: destination)
        }
        func close(session: String) throws { try inner.close(session: session) }
    }

    /// S15 cold: words typed before the budget's index is ready get their budget results once it
    /// is, with no other keystroke (the page said `loading`; the session asks again, as the
    /// engine expects), and asking stops once nothing is loading or the search closes.
    func testS15WordsTypedBeforeTheIndexIsReadyGetTheirResults() async throws {
        let service = LoadingFirst(SampleSearchService(budget: Self.sample), pages: 3)
        let environment = SearchEnvironment(scene: "s15-cold", budgetId: "sample", token: "t1", access: .open, viewMonth: "2026-12", today: "2026-12-17")
        let session = SearchSession(service: service, run: { $0() })
        session.loadingRetry = .milliseconds(20)
        session.start(origin: SearchOrigin(tab: .budget, page: "budget"), environment: environment)
        session.text = "maple"
        try await until("results") { session.page.map { $0.state(of: .budget) == .complete && !$0.groups.filter { $0.kind == .transactions }.isEmpty } == true }
        XCTAssertEqual(session.text, "maple")
        let asked = service.asked
        XCTAssertGreaterThanOrEqual(asked, 4, "three loading pages, then the results")
        try await Task.sleep(for: .milliseconds(150))
        XCTAssertEqual(service.asked, asked, "no more asking once it's complete")

        // Closing while a source loads stops the asking.
        let slow = LoadingFirst(SampleSearchService(budget: Self.sample), pages: 1_000)
        let closing = SearchSession(service: slow, run: { $0() })
        closing.loadingRetry = .milliseconds(20)
        closing.start(origin: SearchOrigin(tab: .budget, page: "budget"), environment: environment)
        closing.text = "maple"
        try await Task.sleep(for: .milliseconds(100))
        closing.close()
        let stopped = slow.asked
        try await Task.sleep(for: .milliseconds(150))
        XCTAssertEqual(slow.asked, stopped, "closed: nothing more asked")
    }

    // MARK: S01 Shared matcher

    /// S01: "Recheck against global Search and See all". For the review's register examples, the
    /// strict and inclusive bounds at 72.40 and a zero-hit word, the Transactions group of global
    /// search lists exactly what its See all opens in this app's register (the See all mapping,
    /// the register's own filter and the matcher), and the group's total is that count.
    func testS01TheTransactionsGroupIsWhatSeeAllOpensHere() async throws {
        let (environment, _, snapshot) = try await open(Self.sample, scene: "s01-see-all")
        let opened = try await engineSession(environment)
        defer { try? service.close(session: opened.session) }
        let budget = try XCTUnwrap(snapshot.budget)
        let cases: [(String, [SearchChip], Int)] = [
            ("soap", [.category(categoryId: "food", subcategoryId: nil, plain: false)], 0),
            ("Market Maple", [], 3), ("Elm counter", [], 1), ("Checking", [], 5), ("cafe", [], 1), ("بقالة", [], 1),
            ("72.40", [], 1), ("٧٢٫٤٠", [], 1), ("apples", [], 1),
            (">72.40", [], 0), (">=72.40", [], 1), ("≥72.40", [], 1), ("<72.40", [], 4), ("<=72.40", [], 5),
            ("xyz-no-hit", [], 0), ("Maple", [.payeeIs(payee: "Maple Market")], 2),
        ]
        for (text, chips, expected) in cases {
            let page = try ask(opened, environment, text, scope: .transactions, filters: chips)
            let group = page.groups.first { $0.kind == .transactions }
            // The engine lifts the top receipt into Best match; the group's total still counts it.
            let lifted = page.best.flatMap { $0.kind == .transaction ? [String($0.key.dropFirst("transaction:".count))] : nil } ?? []
            let listed = lifted + (group?.hits ?? []).map { String($0.key.dropFirst("transaction:".count)) }
            XCTAssertEqual(listed.count, expected, "\(text) \(chips): every match is listed, the best one included")
            guard let group, let seeAll = group.seeAll else {
                // One match: it's the best match itself, and there's no group to see all of.
                XCTAssertLessThanOrEqual(expected, 1, "\(text): See all is offered whenever there's more than the best match")
                continue
            }
            XCTAssertEqual(group.total, expected, "\(text) \(chips): what \"See all N\" says, the engine's total as it is")
            guard case .register(let opening)? = SearchRoutes.handler(seeAll.key)?.target else { return XCTFail("\(seeAll.key) isn't a register") }
            let target = SearchResultPage.register(opening, args: seeAll.args, budget: budget)
            let shown = try registerIds(target, budget: budget, revision: snapshot.revision)
            XCTAssertEqual(Set(shown), Set(listed), "\(text) \(chips): See all lists the group's receipts and the best one")
            XCTAssertEqual(shown.count, expected, "\(text): See all's count")
        }
        // Expanded ("Show all"), the group itself lists the best one too, and its total is the count.
        for (text, chips, expected) in cases where expected > 1 {
            let page = try ask(opened, environment, text, scope: .transactions, filters: chips, group: .transactions, pageSize: 50)
            let group = page.groups.first { $0.kind == .transactions }
            XCTAssertEqual(group?.total, expected, "\(text): expanded")
            XCTAssertEqual(group?.hits.count, expected, "\(text): expanded rows")
        }
    }

    /// S01 pagination: "Show all" on a group of more than a page lists every match, 50 at a time,
    /// each once (`SearchSession.more`, the engine's `nextCursor`), and its count is the total.
    func testS01ShowAllPagesThroughEveryMatch() async throws {
        var budget = Self.sample
        let small = try XCTUnwrap(budget.rows("transactions").first { $0.text("id") == "small" })
        var many = budget.rows("transactions")
        for i in 0..<123 {
            var copy = small
            copy["id"] = .string("copy\(i)")
            copy["date"] = .string(String(format: "2026-1%d-%02d", i % 2, 1 + i % 28))
            many.append(copy)
        }
        budget["transactions"] = .array(many)
        let (environment, _, _) = try await open(budget, scene: "s01-pages")
        let session = SearchSession(service: service)
        session.start(origin: SearchOrigin(tab: .budget, page: "budget"), environment: environment)
        defer { session.close() }
        try await ready(session)
        session.text = "maple"
        session.scope = .transactions
        try await until("first page") { session.page?.groups.first { $0.kind == .transactions }.map { $0.total ?? 0 } ?? 0 > 0 && session.page?.request == session.request }
        let total = try XCTUnwrap(session.page?.groups.first { $0.kind == .transactions }?.total)
        XCTAssertEqual(total, 126, "the sample's three Maple receipts and 123 copies")
        session.expand(.transactions)
        try await until("expanded") { session.page?.request == session.request && session.page?.groups.first { $0.kind == .transactions }?.hits.count == 50 }
        var rounds = 0
        while session.hasMore && rounds < 10 {
            let before = session.page?.groups.first { $0.kind == .transactions }?.hits.count ?? 0
            session.more()
            try await until("more") { session.page?.request == session.request && (session.page?.groups.first { $0.kind == .transactions }?.hits.count ?? 0) > before }
            rounds += 1
        }
        let keys = session.page?.groups.first { $0.kind == .transactions }?.hits.map(\.key) ?? []
        XCTAssertEqual(keys.count, total, "every match listed")
        XCTAssertEqual(Set(keys).count, keys.count, "each once")
        XCTAssertEqual(rounds, 2, "126 rows: 50, then 50, then 26")
        XCTAssertFalse(session.hasMore)
        // New words start over at a page.
        session.text = "maple market"
        try await until("new words") { session.page?.request == session.request }
        XCTAssertNil(session.expanded)
    }

    /// S01 deletions: a receipt deleted while search is open leaves the results once the session
    /// refreshes; its row's destination is refused at selection; a register view that listed it
    /// says one is missing.
    func testS01ADeletedReceiptLeavesSearchAndItsRegisterView() async throws {
        let (environment, repository, snapshot) = try await open(Self.sample, scene: "s01-deleted")
        let session = SearchSession(service: service)
        session.start(origin: SearchOrigin(tab: .budget, page: "budget"), environment: environment)
        defer { session.close() }
        try await ready(session)
        session.text = "apples"
        try await until("apples") { session.page?.request == session.request && self.hits(session.page!).contains { $0.key == "transaction:mixed" } }
        let row = try XCTUnwrap(hits(try XCTUnwrap(session.page)).first { $0.key == "transaction:mixed" })
        let key = session.opened?.contextKey

        try EngineEdits.elsewhere(["transactions": ["upsert": [], "delete": ["mixed"]]], at: snapshot)
        let after = try await repository.load()
        var moved = environment
        moved.token = after.revision
        session.update(moved)
        try await until("refreshed") { session.opened.map { !$0.contextKey.isEmpty && $0.contextKey != key } == true && session.page?.contextKey == session.opened?.contextKey }
        XCTAssertFalse(hits(try XCTUnwrap(session.page)).contains { $0.key == "transaction:mixed" }, "gone from the results")
        let destination = try XCTUnwrap(row.destination)
        let resolved = try service.resolve(session: try XCTUnwrap(session.opened).session, context: moved.context(handlers: SearchRoutes.handlerInfo), destination: destination)
        XCTAssertFalse(resolved.valid, "the old row isn't opened")

        let budget = try XCTUnwrap(after.budget)
        var ids = SearchDestinationArgs()
        ids.transactionIds = ["mixed", "small"]
        let target = SearchResultPage.register(.query, args: ids, budget: budget)
        let base = RegisterBase(index: RegisterIndex(budget: budget), account: "", budget: budget, today: "2026-12-17")
        let shown = base.shown(registerFilter(target), schedules: [])
        XCTAssertEqual(shown.sections.flatMap(\.lines).map(\.id), ["small"])
        XCTAssertEqual(shown.missing, 1, "one of search's ids is no longer in the budget")
    }

    /// S01 export: the register's CSV of a search's view is whole receipts (a match on the apples
    /// line exports the soap line too), never the budget for no matches (the export button is off
    /// while the list is empty, and an empty id list exports no rows).
    func testS01ExportIsWholeReceipts() throws {
        let csv = try NativeCore.engine("exportRegister", budget: Self.sample, params: ["ids": ["mixed"]]).string
        let rows = csv.split(whereSeparator: \.isNewline).dropFirst()
        XCTAssertEqual(rows.count, 2, csv)
        XCTAssertTrue(csv.contains("apples") && csv.contains("soap"), csv)
        let none = try NativeCore.engine("exportRegister", budget: Self.sample, params: ["ids": []]).string
        XCTAssertEqual(none.split(whereSeparator: \.isNewline).count, 1, "the header alone: \(none)")
    }

    // MARK: S02 Transfers

    /// S02: the movement into Savings is one receipt; "Reserve" there shows the 30 leg alone, and
    /// clearing that row clears the 30 leg only: the 20 leg keeps its own status, flag and memo,
    /// and Savings' cleared balance moves by 30. A reconciled leg is never changed.
    func testS02ClearingAReserveRowClearsOnlyItsLeg() async throws {
        let (environment, repository, snapshot) = try await open(Self.sample, scene: "s02")
        let budget = try XCTUnwrap(snapshot.budget)
        // The register's own query for "Reserve" on Savings, through the matcher.
        let target = RegisterTarget(account: "savings", search: "Reserve")
        var filter = registerFilter(target)
        let prepared = try matcher.prepare(expectedToken: environment.token)
        defer { try? matcher.release(handle: prepared.handle) }
        let query = try XCTUnwrap(RegisterMatchQuery.make(filter))
        filter.matched = RegisterMatched(key: "reserve", prepared: prepared,
                                         matches: try matcher.query(handle: prepared.handle, query: query, account: "savings", today: "2026-12-17"))
        let base = RegisterBase(index: RegisterIndex(budget: budget), account: "savings", budget: budget, today: "2026-12-17")
        let row = try XCTUnwrap(base.shown(filter, schedules: []).sections.flatMap(\.lines).first)
        XCTAssertEqual([row.id, "\(row.amount)", row.cleared, row.memo], ["legs", "3000", "uncleared", "Reserve"])
        XCTAssertEqual(row.legs, [1], "the row stands for the 30 leg")

        let t = try XCTUnwrap(budget.row("transactions", id: "legs"))
        let cleared = try XCTUnwrap(TransactionsList.clearing(t, legs: row.legs, account: "savings"))
        XCTAssertEqual(cleared.rows("splits").map { $0.text("transferStatus") }, ["cleared", "cleared"], "the 30 leg cleared, the 20 leg as it was")
        let again = try XCTUnwrap(TransactionsList.clearing(cleared, legs: row.legs, account: "savings"))
        XCTAssertEqual(again.rows("splits").map { $0.text("transferStatus") }, ["cleared", "uncleared"], "unclearing the 30 leg leaves the 20 leg cleared")
        XCTAssertNil(TransactionsList.clearing(t, legs: row.legs, account: "checking"), "a leg into Savings isn't Checking's")
        var reconciled = t
        var splits = t.rows("splits")
        splits[1]["transferStatus"] = "reconciled"
        reconciled["splits"] = .array(splits)
        XCTAssertNil(TransactionsList.clearing(reconciled, legs: [1], account: "savings"), "a reconciled leg stays")

        // Saved as the row saves it: the 20 leg's flag, memo and status are untouched in the store.
        let saved = try await repository.edit { try $0.upsertRecord("transactions", ["id": "legs", "splits": cleared["splits"]]) }
        let stored = try XCTUnwrap(try EngineEdits.stored().row("transactions", id: "legs")).rows("splits")
        XCTAssertEqual(stored.map { $0.text("transferStatus") }, ["cleared", "cleared"])
        XCTAssertEqual(stored.map { $0["transferSource"].text("flag_color") }, ["blue", "red"])
        XCTAssertEqual(stored.map { $0["transferSource"].text("memo") }, ["Vault", "Reserve"])
        // Running balances: Savings' cleared balance moves from the 20 leg alone to both legs (20 + 30).
        let before = try XCTUnwrap(snapshot.summary?.rows("accounts").first { $0.text("id") == "savings" })
        let after = try XCTUnwrap(saved.summary?.rows("accounts").first { $0.text("id") == "savings" })
        XCTAssertEqual(before.long("cleared"), 2000, "\(before)")
        XCTAssertEqual(after.long("cleared"), 5000, "\(after)")
        XCTAssertEqual(after.long("balance"), before.long("balance"), "clearing moves no money")
    }

    /// S02, search's focus on a leg (`transactions.focus` with the 30 leg's line key, as the engine
    /// sends for a match on some of a receipt's lines): in Savings the row shows the 30 leg alone,
    /// marked as open, nothing selected; clearing it is that leg's. On All accounts the receipt's row
    /// leads with the focused line. A receiving leg's memo is Savings' own: global search on All
    /// accounts doesn't find "Reserve" (contract v2, as the register on All accounts).
    func testS02FocusOnALegShowsThatLeg() async throws {
        let (environment, _, snapshot) = try await open(Self.sample, scene: "s02-search")
        let opened = try await engineSession(environment)
        defer { try? service.close(session: opened.session) }
        let budget = try XCTUnwrap(snapshot.budget)
        XCTAssertFalse(hits(try ask(opened, environment, "Reserve")).contains { $0.kind == .transaction }, "a receiving leg's memo, on All accounts")
        // What an amount search gives for the movement (recorded in the report).
        let thirty = hits(try ask(opened, environment, "30.00")).filter { $0.key == "transaction:legs" }
        print("s02 30.00 legs rows: \(thirty.map { "\($0.fields.lines.map(\.lineKey)) \(String(describing: $0.destination))" })")

        for account in ["savings", ""] {
            var args = SearchDestinationArgs()
            args.transactionId = "legs"
            args.lineKeys = ["legs:1"]
            if !account.isEmpty { args.accountId = account }
            let destination = SearchDestinationWire(key: "transactions.focus", args: args)
            let resolved = try service.resolve(session: opened.session, context: environment.context(handlers: SearchRoutes.handlerInfo), destination: destination)
            XCTAssertTrue(resolved.valid, "\(account): \(resolved)")
            guard case .register(let opening)? = SearchRoutes.handler(destination.key)?.target else { return XCTFail(destination.key) }
            let target = SearchResultPage.register(opening, args: resolved.destination.args, budget: budget)
            XCTAssertEqual([target.focus, target.account], ["legs", account])
            XCTAssertEqual(target.focusLines, ["legs:1"])
            XCTAssertTrue(target.only.isEmpty && target.scope == nil, "focus never selects or narrows the list")
            var filter = registerFilter(target)
            filter.focus = RegisterIndex.Filter.focusLines(target.focus, target.focusLines)
            let base = RegisterBase(index: RegisterIndex(budget: budget), account: account, budget: budget, today: "2026-12-17")
            let rows = base.shown(filter, schedules: []).sections.flatMap(\.lines)
            let row = try XCTUnwrap(rows.first { $0.id == "legs" })
            XCTAssertEqual(rows.count, base.shown(registerFilter(RegisterTarget(account: account)), schedules: []).sections.flatMap(\.lines).count,
                           "\(account): every row still listed")
            if account == "savings" {
                XCTAssertEqual([row.amount], [3000], "the 30 leg alone")
                XCTAssertEqual([row.memo, row.cleared], ["Reserve", "uncleared"])
                XCTAssertEqual(row.legs, [1])
                let t = try XCTUnwrap(budget.row("transactions", id: "legs"))
                XCTAssertEqual(TransactionsList.clearing(t, legs: row.legs, account: account)?.rows("splits").map { $0.text("transferStatus") }, ["cleared", "cleared"])
            } else {
                XCTAssertEqual(row.amount, -5000, "the receipt's own amount")
                XCTAssertTrue(row.chips.first?.text.contains("30") == true, "\(row.chips.map(\.text))")
                XCTAssertTrue(row.legs.isEmpty)
            }
        }
    }

    // MARK: S03 Saved views

    /// S03: a schema 2 view a later build wrote, with query fields this build doesn't know (the shared
    /// fixture's v4: `mode` on the query, `weight` on a term), would be refused by the matcher. It's
    /// listed as a newer version's (the alert's "A newer version of UrBudget saved this view", with no
    /// repair), never opened or sent, and kept byte for byte when this build writes the list. Search
    /// gives it as broken (its result opens the Repair alert) and doesn't count it as one to repair.
    func testS03AViewFromALaterBuildIsANewerVersionsAndNeverRuns() throws {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "saved-views-v2", withExtension: "json"))
        let v4 = try XCTUnwrap(try JSON.parse(Data(contentsOf: url))["views"].array.first { $0.text("bytes").contains(#""id":"v4""#) }).text("bytes")
        let suite = "S03-\(UUID().uuidString)"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        let scope = SavedViews.Scope(profile: "local", budget: "b1")
        defaults.set(Data(#"{"version":1,"views":["#.utf8) + Data(v4.utf8) + Data("]}".utf8), forKey: scope.key)

        let listed = try XCTUnwrap(SavedViews.load(defaults, scope).first)
        XCTAssertEqual(listed.id, "v4")
        XCTAssertEqual(SavedViews.problems(listed, in: [:]), [.newer])
        XCTAssertFalse(SearchClientSourcesReader.repairable([.newer]))
        let sources = SearchClientSourcesReader.make(profile: "local", budgetId: "b1", sync: nil, views: [listed], budget: [:])
        XCTAssertEqual(sources.savedViews.map(\.broken), [true])
        XCTAssertEqual(sources.attention?.groups.first { $0.kind == "savedViewRepair" }?.count, 0)
        // Its result, even given as an ordinary saved view's: the register with the alert, never the view.
        var args = SearchDestinationArgs()
        args.savedViewId = "v4"
        for opening in [RegisterOpening.savedView, .savedViewRepair] {
            let target = SearchResultPage.register(opening, args: args, budget: [:], views: [listed])
            XCTAssertNil(target.view, "\(opening)")
            XCTAssertEqual(target.repair, "v4", "\(opening)")
        }
        SavedViews.save(defaults, scope, name: "Mine", .init())
        let stored = String(decoding: defaults.data(forKey: scope.key) ?? Data(), as: UTF8.self)
        XCTAssertEqual(RawJSON.elements(of: "views", in: stored)?.first, v4, "kept as it was")
    }

    /// S03 (register contract section 4): each field a later build could add, or a chip of a kind
    /// this build doesn't know, makes a view a newer version's on its own. A chip of a known kind
    /// that the phone's register can't edit, or with a value it can't read, doesn't: that view has
    /// "a filter this version of UrBudget can't use", as before.
    func testS03WhatALaterBuildWrote() throws {
        func view(_ query: String) throws -> SavedViews.View {
            let bytes = #"{"account":"","budget":"b1","id":"x","name":"X","order":{"desc":true,"key":"date"},"query":"# + query + #","schema":2}"#
            return try XCTUnwrap(SavedViews.schema2(try JSON.parse(Data(bytes.utf8))), query)
        }
        for query in [#"{"mode":"all","terms":[],"text":""}"#,
                      #"{"terms":[{"field":"memo","value":"rent","weight":2}],"text":""}"#,
                      #"{"terms":[{"field":"mood","value":"happy"}],"text":""}"#,
                      #"{"dates":{"anchor":"end","from":"2026-11-01","preset":"custom"},"terms":[],"text":""}"#,
                      #"{"terms":[{"field":"category","id":"food","subcategory":{"depth":2,"id":"sc","mode":"id"},"value":"Food"}],"text":""}"#] {
            XCTAssertEqual(SavedViews.problems(try view(query), in: [:]), [.newer], query)
        }
        for query in [#"{"terms":[{"field":"payee","value":"Maple"}],"text":""}"#,
                      #"{"terms":[{"field":"amount","op":"!=","value":5}],"text":""}"#] {
            XCTAssertEqual(SavedViews.problems(try view(query), in: [:]), [.unreadable], query)
        }
        XCTAssertEqual(SavedViews.problems(try view(#"{"terms":[{"field":"status","value":"cleared"}],"text":""}"#), in: [:]), [])

        // The desktop's schema 1 with a chip of a kind this build doesn't know: the same, and no
        // repair, which would write the newer device's view without that chip.
        let suite = "S03-kind-\(UUID().uuidString)"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        let scope = SavedViews.Scope(profile: "local", budget: "b1")
        let stored = #"{"version":1,"views":[{"account":"","budget":"b1","id":"d1","name":"Happy","order":{"desc":true,"key":"date"},"predicates":{"terms":[{"field":"mood","value":"happy"}],"text":""},"schema":1}]}"#
        defaults.set(Data(stored.utf8), forKey: scope.key)
        let listed = try XCTUnwrap(SavedViews.load(defaults, scope).first)
        XCTAssertEqual(listed.schema, 1)
        XCTAssertEqual(SavedViews.problems(listed, in: [:]), [.newer])
        XCTAssertFalse(SearchClientSourcesReader.repairable(SavedViews.problems(listed, in: [:])))
        SavedViews.save(defaults, scope, name: "Mine", .init())
        let after = String(decoding: defaults.data(forKey: scope.key) ?? Data(), as: UTF8.self)
        XCTAssertEqual(RawJSON.elements(of: "views", in: after)?.first, RawJSON.elements(of: "views", in: stored)?.first, "never rewritten")
    }

    /// S03: a saved view's result opens that view, on its own account with its filters, dates and
    /// order, as another register opens it (it opened the whole register before). One with a problem
    /// opens its Repair alert instead.
    func testS03ASavedViewsResultOpensTheView() {
        let budget: JSON = ["accounts": [["id": "checking", "name": "Checking"]], "categories": []]
        let scope = SavedViews.Scope(profile: "local", budget: "b1")
        var state = SavedViews.State()
        state.account = "checking"
        state.status = "cleared"
        state.search = "maple"
        state.preset = "lastMonth"
        state.order = "amount"
        state.minimum = 1_000
        let good = SavedViews.view(scope, name: "Checking cleared", state, id: "good")
        state.account = "gone"
        let gone = SavedViews.view(scope, name: "Old card", state, id: "gone")
        var args = SearchDestinationArgs()
        args.savedViewId = "good"
        let target = SearchResultPage.register(.savedView, args: args, budget: budget, views: [gone, good])
        XCTAssertEqual(target.account, "checking")
        XCTAssertEqual(target.view?.id, "good")
        XCTAssertEqual(target.view?.state, SavedViews.state(of: good))
        XCTAssertEqual(target.view?.state.status, "cleared")
        XCTAssertEqual(target.view?.state.order, "amount")
        XCTAssertEqual(target.view?.state.minimum, 1_000)
        XCTAssertNil(target.repair)
        args.savedViewId = "gone"
        let broken = SearchResultPage.register(.savedView, args: args, budget: budget, views: [gone, good])
        XCTAssertNil(broken.view)
        XCTAssertEqual(broken.account, "")
        XCTAssertEqual(broken.repair, "gone")
    }

    // MARK: S04 Attention

    /// S04 on iPhone: for the seven measured cases, search's Needs-a-category count and the list it
    /// opens equal the shared read every other surface uses (Budget's notice, the register's
    /// drill-down and badges: `Uncategorized.Counts`) and the widget snapshot's count.
    func testS04NeedsACategoryAgreesAcrossSearchRegisterAndWidget() async throws {
        // The register opens Needs a category through the app's day: the cases are dated around it.
        let today = Dates.today, tomorrow = Dates.addDays(Dates.today, 1)
        func budget(_ transactions: [JSON], savings: String = "cash", foodName: String = "Groceries") -> JSON {
            ["schemaVersion": 2, "name": "S04", "currency": "USD", "assignments": [],
             "accounts": [["id": "checking", "name": "Checking", "kind": "cash", "openingBalance": 100000, "archived": false],
                          ["id": "savings", "name": "Savings", "kind": .string(savings), "openingBalance": 0, "archived": false]],
             "categories": [["id": "food", "name": .string(foodName), "group": "Everyday", "target": 0]],
             "transactions": .array(transactions)]
        }
        func small(id: String = "small", date: String = today, category: JSON = .null, unassigned: Bool? = nil) -> JSON {
            var split: JSON = ["categoryId": category, "amount": -2000]
            if let unassigned { split["unassigned"] = .bool(unassigned) }
            return ["id": .string(id), "date": .string(date), "accountId": "checking", "payee": "Maple Market", "memo": "",
                    "amount": -2000, "status": "cleared", "splits": [split]]
        }
        let legs: JSON = ["id": "legs", "date": .string(Dates.addDays(today, -3)), "accountId": "checking", "payee": "Move funds", "memo": "", "amount": -5000,
                          "status": "cleared", "splits": [["categoryId": .null, "amount": -2000, "transferAccountId": "savings", "transferStatus": "cleared"],
                                                          ["categoryId": .null, "amount": -3000, "transferAccountId": "savings", "transferStatus": "uncleared"]]]
        var tracked = small()
        tracked["accountId"] = "savings"; tracked["amount"] = 2000; tracked["transferAccountId"] = "checking"; tracked["transferStatus"] = "cleared"
        tracked["splits"] = [["categoryId": .null, "amount": 2000]]
        let cases: [(String, JSON, Int)] = [
            ("move and a categorized purchase", budget([legs, small(date: Dates.addDays(today, -12), category: "food")]), 0),
            ("only the move", budget([legs]), 0),
            ("an outflow recorded on a tracking account", budget([tracked], savings: "tracking"), 1),
            ("a placeholder named Uncategorized", budget([small(category: "food")], foodName: "Uncategorized"), 1),
            ("missing a category tomorrow", budget([small(date: tomorrow)]), 0),
            ("missing a category today", budget([small()]), 1),
            ("left for Unassigned on purpose", budget([small(unassigned: true)]), 0),
            ("today and tomorrow", budget([small(), small(id: "later", date: tomorrow)]), 1),
        ]
        for (index, (name, b, expected)) in cases.enumerated() {
            let shared = Uncategorized.Counts(read: try NativeCore.engine("needsCategory", budget: b, params: ["asOfDate": .string(today)]))
            XCTAssertEqual(shared.total, expected, "\(name): the shared read")
            let widget = try NativeCore.engine("widgetSnapshot", budget: b, params: ["today": .string(today), "billNudgeDays": 7])
            XCTAssertEqual(Int(widget.long("needsCategory")), expected, "\(name): the widget")

            let (environment, _, snapshot) = try await open(b, scene: "s04-\(index)", today: today, viewMonth: String(today.prefix(7)))
            let opened = try await engineSession(environment)
            defer { try? service.close(session: opened.session) }
            let page = try ask(opened, environment, "What needs attention?")
            let answer = try XCTUnwrap(page.best?.answer, name)
            let figure = answer.figures.first { $0.role == "needsCategory" }
            XCTAssertEqual(figure?.count ?? 0, expected, "\(name): search's count")
            XCTAssertNotEqual(answer.summary, expected > 0 ? "nothingNeedsAttention" : "", name)
            // The group's list, as this app opens it, is the set the shared read counted.
            if expected > 0 {
                let link = try XCTUnwrap(page.best?.related.first { $0.role == "needsCategory" }?.destination, name)
                XCTAssertEqual(link.args.to, today, "\(name): the engine dates the list through the day it counted")
                guard case .register(let opening)? = SearchRoutes.handler(link.key)?.target else { return XCTFail("\(name): \(link.key)") }
                let target = SearchResultPage.register(opening, args: link.args, budget: snapshot.budget)
                let listed = try registerIds(target, budget: try XCTUnwrap(snapshot.budget), revision: snapshot.revision, today: today)
                XCTAssertEqual(Set(listed), Set(shared.ids), "\(name): what opens is what was counted (\(link.args))")
                // Typed, the same count.
                let typed = try ask(opened, environment, "needs a category")
                let group = hits(typed).first { $0.key.contains("needsCategory") || $0.answer?.figures.contains { $0.role == "needsCategory" } == true }
                XCTAssertNotNil(group, "\(name): typed")
            }
        }
    }

    // MARK: S08 Subcategories

    /// S08 on iPhone: case A4 of the subcategory fixture, raised to schema 3 as it's prepared
    /// (importing it is the preparation); search's answers on this app's calls give Food 55,
    /// Groceries 40, Coffee 5, plain 10, Available 445 and the card's reserve 45, and searching
    /// writes nothing (the schema stays what preparing it gave).
    func testS08A4OnTheEngine() async throws {
        let fixture = Self.file("shared/fixtures/subcategories.json")
        var budget = fixture["budget"]
        budget["transactions"] = fixture["cases"]["A4"]["transactions"]
        let (environment, repository, snapshot) = try await open(budget, scene: "s08", today: "2026-10-20", viewMonth: "2026-10")
        let schema = try EngineEdits.stored().long("schemaVersion")
        XCTAssertGreaterThanOrEqual(schema, 3, "prepared at schema 3")
        let opened = try await engineSession(environment)
        defer { try? service.close(session: opened.session) }
        func figure(_ text: String, _ role: String) throws -> Int64? {
            try XCTUnwrap(try ask(opened, environment, text).best?.answer, text).figures.first { $0.role == role }?.amount
        }
        XCTAssertEqual(try figure("How much did I spend on food & drinks?", "spent"), 5500)
        XCTAssertEqual(try figure("How much did I spend on groceries?", "spent"), 4000)
        XCTAssertEqual(try figure("How much did I spend on coffee?", "spent"), 500)
        let left = try XCTUnwrap(try ask(opened, environment, "How much is left in groceries?").best?.answer)
        XCTAssertEqual(left.summary, "availableInParent")
        XCTAssertEqual(left.figures.first { $0.role == "available" }?.amount, 44500)
        XCTAssertTrue(SearchWords.answer(left, currency: "USD", budget: budget, masked: false).shown.contains("445"))
        XCTAssertEqual(try figure("Why is my card payment short?", "available"), 4500)
        // Plain: Food's lines with no child, from the same answer's lines.
        let food = try XCTUnwrap(try ask(opened, environment, "How much did I spend on food & drinks?").best?.answer)
        XCTAssertEqual(food.lines.filter { $0.subcategoryId == nil }.reduce(0) { $0 + $1.amount }, 1000)
        // The children as rows, with their path and the parent's Available.
        let coffee = try XCTUnwrap(try ask(opened, environment, "coffee").best)
        XCTAssertEqual(coffee.kind, .subcategory)
        XCTAssertEqual(coffee.fields.path, ["Everyday", "Food & Drinks", "Coffee"])
        XCTAssertEqual(coffee.fields.available, 44500)
        XCTAssertNotNil(coffee.destination.flatMap { SearchRoutes.handler($0.key) }, "\(String(describing: coffee.destination))")
        // Nothing written, nothing raised.
        let after = try await repository.load()
        XCTAssertEqual(after.revision, snapshot.revision)
        XCTAssertEqual(try EngineEdits.stored().long("schemaVersion"), schema)
    }

    // MARK: S09 Bills

    /// S09 on iPhone: on 17 December the seven-day window is the 17th through the 24th: a bill on
    /// the 24th is in it and one on the 25th isn't; a one-day scope never widens.
    func testS09TheWindowNeverWidens() async throws {
        let (environment, _, _) = try await open(Self.engineFixture, scene: "s09")
        let opened = try await engineSession(environment)
        defer { try? service.close(session: opened.session) }
        let week = try XCTUnwrap(try ask(opened, environment, "What's due in the next 7 days?").best?.answer)
        XCTAssertEqual([week.period?.from, week.period?.to], ["2026-12-17", "2026-12-24"])
        let dates = week.figures.compactMap(\.date)
        XCTAssertTrue(dates.allSatisfy { $0 >= "2026-12-17" && $0 <= "2026-12-24" }, "\(dates)")
        let today = try XCTUnwrap(try ask(opened, environment, "What's due today?").best?.answer)
        XCTAssertEqual([today.period?.from, today.period?.to], ["2026-12-17", "2026-12-17"])
        XCTAssertTrue(today.figures.compactMap(\.date).allSatisfy { $0 == "2026-12-17" }, "\(today.figures)")
    }

    // MARK: S12 Freshness

    /// S12: a new day while search is open refreshes it (`SearchHost.dayChanged`, on
    /// NSCalendarDayChanged): the context's day moves on and a new context key comes back.
    func testS12MidnightRefreshesAnOpenSearch() async throws {
        let (environment, _, _) = try await open(Self.sample, scene: "s12-midnight")
        let host = SearchHost(service: service)
        var day = "2026-12-17"
        host.environment = { var e = environment; e.today = day; return e }
        XCTAssertTrue(host.begin(page: "accounts", accountId: "savings"))
        defer { host.session.close() }
        try await ready(host.session)
        host.session.text = "due next 7 days"
        try await until("first") { host.session.page?.request == host.session.request }
        let key = try XCTUnwrap(host.session.opened?.contextKey)
        day = "2026-12-18"
        NotificationCenter.default.post(name: .NSCalendarDayChanged, object: nil)
        try await until("refreshed") { host.session.opened.map { !$0.contextKey.isEmpty && $0.contextKey != key } == true }
        XCTAssertEqual(host.session.context?.calculation.asOfDate, "2026-12-18")
        XCTAssertEqual(host.session.context?.page, SearchPageContext(page: "accounts", accountId: "savings"), "still opened on Savings")
        try await until("asked again") { host.session.page?.contextKey == host.session.opened?.contextKey }
        XCTAssertEqual(host.session.text, "due next 7 days", "the words stay")
    }

    /// S12 across local midnight, the day injected (the Android column's
    /// `midnightRefreshesTheDayAndRefusesTheDayBeforesReply`): the days an open search counts and
    /// the "today" its answers use move to the new day; the same day twice refreshes once; a search
    /// the app left across midnight (back within its minute) and one under a result open across it
    /// come back on the new day, on the page they were opened from; Back with nothing changed asks
    /// the engine nothing. A reply to a request made the day before is refused, even as the latest
    /// request's.
    func testS12MidnightMovesTheDaysItCountsAndRefusesTheDayBeforesReply() async throws {
        let (environment, _, _) = try await open(Self.engineFixture, scene: "s12-midnight-clock")
        let counted = RefreshCount(service)
        let host = SearchHost(service: counted)
        var day = "2026-12-17"
        // The scene as the app reads it: today's date, and no page (the page is search's own).
        host.environment = { var e = environment; e.today = day; return e }
        XCTAssertTrue(host.begin(page: "budget"))
        let session = host.session
        defer { session.close() }
        try await ready(session)
        let budgetPage = SearchPageContext(page: "budget")
        func period(_ what: String) async throws -> [String?] {
            try await until(what) {
                session.page.map { $0.request == session.request && $0.contextKey == session.opened?.contextKey && $0.best?.answer != nil } == true
            }
            let period = session.page?.best?.answer?.period
            return [period?.from, period?.to]
        }
        session.text = "What's due in the next 7 days?"
        var days = try await period("the 17th")
        XCTAssertEqual(days, ["2026-12-17", "2026-12-24"])

        // Midnight (NSCalendarDayChanged): the seven days start on the 18th.
        day = "2026-12-18"
        host.dayChanged()
        days = try await period("the 18th")
        XCTAssertEqual(days, ["2026-12-18", "2026-12-25"], "the days it counts move on")
        XCTAssertEqual(session.context?.calculation.asOfDate, "2026-12-18")
        XCTAssertEqual(counted.refreshes, 1)
        host.dayChanged()
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertEqual(counted.refreshes, 1, "the same day twice refreshes once")
        session.text = "What's due today?"
        days = try await period("today on the 18th")
        XCTAssertEqual(days, ["2026-12-18", "2026-12-18"], "today is the new day")

        // The app left with search open across the next midnight and back within the minute: the
        // search is refreshed on the 19th before its cover comes off, still Budget's.
        let left = Date()
        session.cover(at: left)
        day = "2026-12-19"
        XCTAssertTrue(session.uncover(at: left.addingTimeInterval(30), environment: host.environment()))
        days = try await period("back on the 19th")
        XCTAssertEqual(days, ["2026-12-19", "2026-12-19"])
        XCTAssertEqual(counted.refreshes, 2)
        XCTAssertEqual(session.context?.page, budgetPage, "still opened on Budget after the app came back")

        // Back from a result with nothing changed: the same search, nothing asked again.
        session.openedResult()
        session.resume(host.environment())
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertEqual(counted.refreshes, 2, "Back with nothing changed refreshes nothing")
        XCTAssertEqual(session.context?.page, budgetPage)
        // A result open across midnight: Back brings the search back on the 20th.
        session.openedResult()
        day = "2026-12-20"
        session.resume(host.environment())
        days = try await period("Back on the 20th")
        XCTAssertEqual(days, ["2026-12-20", "2026-12-20"])
        XCTAssertEqual(counted.refreshes, 3)
        XCTAssertEqual(session.context?.page, budgetPage, "still opened on Budget after Back")
        session.close()

        // A question asked on the 17th whose reply comes after midnight's refresh was asked for.
        let held = HeldWork()
        let late = SearchSession(service: service, run: { held.add($0) })
        late.loadingRetry = .milliseconds(20)
        func settle(_ what: String, _ condition: () -> Bool) async throws {
            for _ in 0..<1_000 {
                if let work = held.takeFirst() { work() }
                try await Task.sleep(for: .milliseconds(10))
                if held.isEmpty && condition() { return }
            }
            XCTFail("timed out \(what)")
        }
        var evening = environment
        evening.today = "2026-12-17"
        late.start(origin: SearchOrigin(tab: .budget, page: "budget"), environment: evening)
        defer { late.close(); while let work = held.takeFirst() { work() } }
        try await settle("ready") { late.page.map { $0.request == late.request && $0.state(of: .budget) == .complete } == true }
        late.text = "What's due today?"
        let asked = late.request
        XCTAssertEqual(held.count, 1, "asked on the 17th")
        var midnight = evening
        midnight.today = "2026-12-18"
        late.update(midnight)
        XCTAssertEqual(held.count, 2, "and midnight's refresh")
        held.takeFirst()?()
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertNotEqual(late.page?.request, asked, "the reply asked on the 17th isn't shown")
        try await settle("the 18th") {
            late.page.map { $0.request == late.request && $0.contextKey == late.opened?.contextKey && $0.best?.answer != nil } == true
        }
        XCTAssertGreaterThan(late.request, asked, "asked again on the 18th")
        let today = late.page?.best?.answer?.period
        XCTAssertEqual([today?.from, today?.to], ["2026-12-18", "2026-12-18"])
    }

    /// S06 "editor guards and tours": the magnifier and ⌘K start nothing while a tour is asked for
    /// or running (⌘K isn't stopped by the tour's layer, which only covers taps), and work again
    /// once it ends.
    func testS06NothingOpensOverATour() async throws {
        let (environment, _, _) = try await open(Self.sample, scene: "s06-tour")
        let host = SearchHost(service: service)
        host.environment = { environment }
        let tour = GuideTour.shared
        let owner = UUID()
        let visible = tour.visible
        defer { tour.end(); tour.remove(.unassigned, owner: owner); tour.visible = visible }
        tour.ask("budget")
        XCTAssertFalse(host.begin(page: "budget"), "a tour asked for")
        tour.visible = CGRect(x: 0, y: 0, width: 400, height: 800)
        tour.place(.unassigned, CGRect(x: 20, y: 100, width: 200, height: 60), owner: owner)
        tour.begin([.unassigned])
        XCTAssertTrue(tour.running)
        XCTAssertNil(tour.request)
        XCTAssertFalse(host.begin(page: "budget"), "a tour running")
        XCTAssertEqual(host.session.phase, .closed)
        tour.end()
        XCTAssertTrue(host.begin(page: "budget"), "after the tour")
        host.close()
        // An editor (a sheet with a draft), a form or a confirmation over the tabs: ⌘K reaches past
        // it, but search doesn't open, so no result lands behind it. Once it's gone, one action.
        host.modalAbove = { true }
        XCTAssertFalse(host.begin(page: "budget"), "a sheet over the tabs")
        host.modalAbove = { false }
        XCTAssertTrue(host.begin(page: "budget"), "with the sheet gone")
        host.session.close()
    }

    /// S12 "original Back path": a result goes above the page search was opened over (a drill-down,
    /// a filtered register), not in its place: the tab's root and each page pushed on it hold a place
    /// on the stack in order, and the result is pushed by the last. A page popped gives its place
    /// up and takes its result with it; Back from a result is its own page's.
    func testS12AResultGoesAboveThePageInUse() {
        let host = SearchHost(service: service)
        host.currentTab = .budget
        let root = UUID(), drill = UUID(), other = UUID()
        host.hold(root, on: .budget)
        host.hold(other, on: .accounts)
        host.hold(drill, on: .budget)
        host.hold(drill, on: .budget)
        host.hold(root, on: .budget)
        host.goToPlace(of: .language, args: SearchDestinationArgs())
        XCTAssertEqual(Array(host.pushed.keys), [drill], "above the drill-down, not over the root")
        XCTAssertEqual(host.pushed[drill]?.target, .page(.settings, anchor: "language"))
        host.release(drill)
        XCTAssertTrue(host.pushed.isEmpty, "popped with its page")
        host.goToPlace(of: .language, args: SearchDestinationArgs())
        XCTAssertEqual(Array(host.pushed.keys), [root], "the drill-down gone: above the root")

        // Back: only the page that pushed it lets it go.
        host.popped(other)
        XCTAssertNotNil(host.pushed[root])
        host.popped(root)
        XCTAssertTrue(host.pushed.isEmpty)
        host.release(root)
        host.release(other)
    }

    /// S12: a result pushed from a drill-down leaves its stack at rest, and Back takes it off. A
    /// register pushed on Accounts is made again with each pass of its stack; its result's
    /// destination, declared on the register itself, was another one each time, the stack updated
    /// for it and made the register again: the app hung (on iPad each time Learn or Settings was
    /// opened from Rewards Card's register).
    func testS12AResultPushedFromADrillDownLeavesTheStackAtRest() async throws {
        let store = BudgetStore(repository: try await TestLibrary.repository())
        store.createBudget(name: "Drill-down", currency: "USD", sample: true)
        await withCheckedContinuation { done in store.afterPending { done.resume() } }
        let host = SearchHost(service: service)
        host.currentTab = .accounts
        let passes = StackPasses()
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        let account = try XCTUnwrap(store.budget?["accounts"].array.first?["id"].string)
        let controller = UIHostingController(rootView: DrillDownStack(passes: passes, account: account)
            .environment(store).environment(SyncCoordinator()).environment(\.searchHost, host))
        window.rootViewController = controller
        window.windowLevel = .alert + 1
        window.makeKeyAndVisible()
        defer { window.isHidden = true }
        func navigation(_ view: UIView) -> UINavigationController? {
            (view.next as? UINavigationController) ?? view.subviews.lazy.compactMap(navigation).first
        }
        func stack() -> Int { navigation(controller.view)?.viewControllers.count ?? 0 }
        try await until("the register") { stack() == 2 }
        try await Task.sleep(for: .seconds(1))

        host.open(SearchDestinationWire(key: "learn.home", args: SearchDestinationArgs()))
        try await until("Learn above the register") { stack() == 3 }
        XCTAssertEqual(host.pushed.count, 1)
        try await Task.sleep(for: .seconds(1))
        let settled = passes.count
        try await Task.sleep(for: .seconds(2))
        XCTAssertLessThanOrEqual(passes.count - settled, 2, "the register made again and again under the result (\(passes.count) passes)")
        XCTAssertEqual(stack(), 3)

        host.session.close()
        navigation(controller.view)?.popViewController(animated: false)
        try await until("Back") { host.pushed.isEmpty }
        XCTAssertEqual(stack(), 2, "back on the register")
    }

    /// S12: two budgets with identical ids, switched while a query is in flight: the reply for the
    /// first never shows for the second (another budget closes the session), and the second
    /// session's results are its own.
    func testS12ASwitchToABudgetWithTheSameIdsDropsTheReplyInFlight() async throws {
        var other = Self.sample
        other["name"] = "Twin"
        var renamed = other.rows("transactions")
        for i in renamed.indices where renamed[i].text("id") == "mixed" { renamed[i]["payee"] = "Twin Grocer" }
        other["transactions"] = .array(renamed)
        let (first, _, _) = try await open(Self.sample, scene: "s12-twins")
        let session = SearchSession(service: service)
        session.start(origin: SearchOrigin(tab: .budget, page: "budget"), environment: first)
        defer { session.close() }
        try await ready(session)
        session.text = "maple"
        // The second budget opens with the same transaction ids while "maple" is on its way.
        let (second, _, _) = try await open(other, scene: "s12-twins")
        XCTAssertNotEqual(first.budgetId, second.budgetId)
        session.update(second)
        XCTAssertEqual(session.phase, .closed, "another budget ends the search")
        XCTAssertNil(session.page)
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertNil(session.page, "the first budget's reply never shows")
        session.start(origin: SearchOrigin(tab: .budget, page: "budget"), environment: second)
        try await ready(session)
        session.text = "maple"
        try await until("second") { session.page?.request == session.request }
        let mixed = hits(try XCTUnwrap(session.page)).first { $0.key == "transaction:mixed" }
        XCTAssertNil(mixed, "Twin Grocer isn't Maple in the second budget")
    }

    /// S12: rename and undo while search is open: each refreshes in place, and the page is the
    /// current revision's (the renamed payee is found; after undo, the old one again).
    func testS12RenameAndUndoRefreshInPlace() async throws {
        let (environment, repository, _) = try await open(Self.sample, scene: "s12-rename")
        let session = SearchSession(service: service)
        session.start(origin: SearchOrigin(tab: .budget, page: "budget"), environment: environment)
        defer { session.close() }
        try await ready(session)
        session.text = "grove"
        try await until("grove") { session.page?.request == session.request && self.hits(session.page!).contains { $0.key == "transaction:credit" } }
        let renamed = try await repository.edit { try $0.upsertRecord("transactions", ["id": "credit", "payee": "Orchard refund"]) }
        var moved = environment
        moved.token = renamed.revision
        session.update(moved)
        try await until("renamed") { session.page?.contextKey == session.opened?.contextKey && session.page?.request == session.request
            && session.opened?.contextKey.isEmpty == false && !self.hits(session.page!).contains { $0.key == "transaction:credit" } }
        session.text = "orchard"
        try await until("orchard") { session.page?.request == session.request && self.hits(session.page!).contains { $0.key == "transaction:credit" } }
        let undone = try await repository.undo()
        moved.token = undone.revision
        session.update(moved)
        try await until("undone") { session.page?.contextKey == session.opened?.contextKey && session.opened?.contextKey.isEmpty == false
            && session.page?.request == session.request && !self.hits(session.page!).contains { $0.key == "transaction:credit" } }
    }

    // MARK: S13 Language

    /// S13 on iPhone (English and the scripts the engine reads in any language): Arabic with and
    /// without its marks, Arabic-Indic and full-width digits, Turkish dotted and dotless i, ß, and
    /// VND's dot-grouped amounts, through this app's calls; and two quick language switches drop
    /// every reply from before them, even after switching back.
    func testS13ScriptsAndLanguageSwitches() async throws {
        var budget = Self.sample
        var rows = budget.rows("transactions")
        rows.append(["id": "turkish", "date": "2026-12-10", "accountId": "checking", "payee": "Işık Market", "memo": "İstanbul",
                     "amount": -1500, "status": "cleared", "splits": [["categoryId": "home", "amount": -1500]]])
        rows.append(["id": "german", "date": "2026-12-11", "accountId": "checking", "payee": "Großmarkt", "memo": "",
                     "amount": -2500, "status": "cleared", "splits": [["categoryId": "home", "amount": -2500]]])
        budget["transactions"] = .array(rows)
        let (environment, _, _) = try await open(budget, scene: "s13")
        let opened = try await engineSession(environment)
        defer { try? service.close(session: opened.session) }
        for (text, key) in [("بقالة", "transaction:small"), ("بَقَّالَة", "transaction:small"), ("٧٢٫٤٠", "transaction:mixed"),
                            ("７２．４０", "transaction:mixed"), ("ｍａｐｌｅ", "transaction:small"), ("isik", "transaction:turkish"),
                            ("ışık", "transaction:turkish"), ("istanbul", "transaction:turkish"), ("grossmarkt", "transaction:german"),
                            ("großmarkt", "transaction:german"), ("Maple بقالة", "transaction:small")] {
            XCTAssertTrue(hits(try ask(opened, environment, text)).contains { $0.key == key }, "\(text) didn't find \(key)")
        }
        // ألوان is a word, not "ال" plus a name: it finds nothing here rather than everything.
        XCTAssertFalse(hits(try ask(opened, environment, "ألوان")).contains { $0.kind == .transaction })

        // Two quick language switches: the session refreshes each time and replies from before are refused.
        let session = SearchSession(service: service)
        session.start(origin: SearchOrigin(tab: .budget, page: "budget"), environment: environment)
        try await ready(session)
        session.text = "maple"
        try await until("maple") { session.page?.request == session.request }
        let english = try XCTUnwrap(session.page)
        var arabic = environment
        arabic.language = "ar"
        session.update(arabic)
        XCTAssertNil(session.page, "the page goes with the language")
        session.update(environment)
        try await until("back") { session.page?.request == session.request && session.page?.contextKey == session.opened?.contextKey }
        XCTAssertGreaterThan(session.opened?.languageEpoch ?? 0, english.languageEpoch, "a new epoch even after switching back")
        XCTAssertFalse(session.accept(english), "the reply from before the switches is refused")
        session.close()

        // VND, dot-grouped (imported last: the library's open budget is the one search reads): 25.000 is twenty-five thousand whole units.
        var vnd = Self.sample
        vnd["currency"] = "VND"
        vnd["numberFormat"] = ["decimal": ",", "group": "."]
        var vrows = vnd.rows("transactions")
        vrows.append(["id": "pho", "date": "2026-12-09", "accountId": "checking", "payee": "Phở Hà Nội", "memo": "",
                      "amount": -2_500_000, "status": "cleared", "splits": [["categoryId": "food", "amount": -2_500_000]]])
        vnd["transactions"] = .array(vrows)
        // The budget's own number format: the app sends no decimal of its own.
        let (v, _, _) = try await open(vnd, scene: "s13-vnd")
        let vs = try await engineSession(v)
        defer { try? service.close(session: vs.session) }
        XCTAssertTrue(hits(try ask(vs, v, "25.000")).contains { $0.key == "transaction:pho" }, "25.000 VND")
        XCTAssertTrue(hits(try ask(vs, v, "pho")).contains { $0.key == "transaction:pho" }, "pho for Phở")

    }

    /// S13 "two rapid language switches", made deterministic: the app's runner is concurrent, so
    /// two refreshes close together could reach the engine in either order and leave it on the
    /// older language (the switch test above failed now and then that way). Refreshes go one at a
    /// time: the second waits for the first, then is sent as the environment is then.
    func testS13TwoQuickLanguageSwitchesReachTheEngineInOrder() async throws {
        let (environment, _, _) = try await open(Self.sample, scene: "s13-order")
        let held = HeldWork()
        let session = SearchSession(service: service, run: { held.add($0) })
        session.loadingRetry = .milliseconds(20)
        // Runs what's held, last first, until nothing is and `condition` holds.
        func settle(_ what: String, _ condition: () -> Bool) async throws {
            for _ in 0..<1_000 {
                if let work = held.takeLast() { work() }
                try await Task.sleep(for: .milliseconds(10))
                if held.isEmpty && condition() { return }
            }
            XCTFail("timed out \(what)")
        }
        let answered = { session.page.map { $0.request == session.request && $0.contextKey == session.opened?.contextKey && $0.state(of: .budget) == .complete } == true }
        session.start(origin: SearchOrigin(tab: .budget, page: "budget"), environment: environment)
        try await settle("ready", answered)
        let before = try XCTUnwrap(session.opened?.languageEpoch)

        var arabic = environment
        arabic.language = "ar"
        session.update(arabic)
        session.update(environment)
        XCTAssertEqual(held.count, 1, "one refresh at a time")
        held.takeLast()?()
        try await until("the second refresh") { held.count == 1 }
        try await settle("refreshed", answered)
        XCTAssertGreaterThan(session.opened?.languageEpoch ?? 0, before, "a new epoch even after switching back")
        session.text = "maple"
        try await settle("maple", answered)
        XCTAssertTrue(session.page?.groups.flatMap(\.hits).contains { $0.key == "transaction:small" } == true, "answered under the newest context")
        session.close()
        while let work = held.takeLast() { work() }
    }

    /// S13 with a hardware keyboard (the Android column's item): Escape is Back in search. The
    /// sheet's controller has the key command, ahead of the field being typed in and of the
    /// system, except while an input method composes there or something (a menu, a form) is shown
    /// over search. Each press is one step: open Related
    /// links, then an expanded group, then Close, which gives back the screen it was opened over.
    func testS13EscapeFromAKeyboardIsBack() async throws {
        let controller = SearchSheetController(rootView: AnyView(EmptyView()))
        var escaped = 0
        controller.onEscape = { escaped += 1 }
        let command = try XCTUnwrap(controller.keyCommands?.first { $0.input == UIKeyCommand.inputEscape })
        XCTAssertEqual(command.modifierFlags, [])
        XCTAssertTrue(command.wantsPriorityOverSystemBehavior, "ahead of the field being typed in")
        let action = try XCTUnwrap(command.action)
        XCTAssertTrue(controller.canPerformAction(action, withSender: command))
        controller.perform(action)
        XCTAssertEqual(escaped, 1)
        // Marked text an input method is composing keeps its Escape.
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: 400))
        let field = UITextField(frame: CGRect(x: 0, y: 0, width: 300, height: 44))
        window.addSubview(field)
        window.isHidden = false
        XCTAssertFalse(SearchSheetController.composing(in: window))
        if field.becomeFirstResponder() {
            field.setMarkedText("こう", selectedRange: NSRange(location: 2, length: 0))
            XCTAssertTrue(SearchSheetController.composing(in: window), "composing")
            field.unmarkText()
            XCTAssertFalse(SearchSheetController.composing(in: window))
            field.resignFirstResponder()
        }
        window.isHidden = true
        // Something shown over search (a menu, a form) keeps its Escape.
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        let shown = scene.map { UIWindow(windowScene: $0) } ?? UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: 800))
        shown.rootViewController = controller
        shown.isHidden = false
        let over = expectation(description: "shown over search")
        controller.present(UIViewController(), animated: false) { over.fulfill() }
        await fulfillment(of: [over], timeout: 10)
        XCTAssertNotNil(controller.presentedViewController)
        XCTAssertFalse(controller.canPerformAction(action, withSender: command), "not under something shown over search")
        let gone = expectation(description: "gone")
        controller.dismiss(animated: false) { gone.fulfill() }
        await fulfillment(of: [gone], timeout: 10)
        XCTAssertTrue(controller.canPerformAction(action, withSender: command), "again once it's gone")
        shown.isHidden = true

        let (environment, _, _) = try await open(Self.sample, scene: "s13-escape")
        let host = SearchHost(service: service)
        host.environment = { environment }
        XCTAssertTrue(host.begin(page: "budget"))
        defer { host.session.close() }
        try await ready(host.session)
        host.session.text = "maple"
        try await until("maple") { host.session.page?.request == host.session.request }
        host.session.toggleRelated("transaction:small")
        host.session.expand(.transactions)
        host.escape()
        XCTAssertTrue(host.session.relatedOpen.isEmpty, "Related closes first")
        XCTAssertEqual(host.session.expanded, .transactions)
        XCTAssertEqual(host.session.phase, .open)
        host.escape()
        XCTAssertNil(host.session.expanded, "then the expanded group")
        XCTAssertEqual(host.session.phase, .open)
        XCTAssertEqual(host.session.text, "maple", "the words stay")
        host.escape()
        XCTAssertEqual(host.session.phase, .closed, "then search closes")
    }

    // MARK: S14 Privacy

    /// S14: hiding amounts while a query is on its way: the page goes at once, the next one has no
    /// memo excerpt, and typed bounds stay readable in the field and the interpretation. Searching a
    /// practice budget shows its rows and writes nothing; an empty library offers app and Learn only.
    func testS14HidingMidQueryPracticeAndEmptyLibrary() async throws {
        let (environment, repository, snapshot) = try await open(Self.sample, scene: "s14")
        let session = SearchSession(service: service)
        session.start(origin: SearchOrigin(tab: .budget, page: "budget"), environment: environment)
        defer { session.close() }
        try await ready(session)
        session.text = "cafe"
        var hidden = environment
        hidden.hideAmounts = true
        session.update(hidden)
        XCTAssertNil(session.page, "nothing shown from before hiding")
        try await until("hidden page") { session.page?.request == session.request && session.page?.contextKey == session.opened?.contextKey && session.page?.best != nil }
        let row = try XCTUnwrap(hits(try XCTUnwrap(session.page)).first { $0.key == "transaction:other" })
        XCTAssertNil(row.fields.excerpt, "no memo text while hidden")
        XCTAssertEqual(row.fields.matched, .memo)
        XCTAssertEqual(SearchWords.detail(row, budget: Self.sample, hidden: true).contains(String(localized: "Matched memo")), true)
        session.text = ">20 <80"
        try await until("bounds") { session.page?.request == session.request }
        XCTAssertEqual(session.text, ">20 <80", "the typed bounds stay as typed")
        let interpreted = String(describing: session.page?.interpretation)
        XCTAssertFalse(interpreted.contains(AmountPrivacy.mask), interpreted)

        let unchanged = try await repository.load()
        XCTAssertEqual(unchanged.revision, snapshot.revision, "searching wrote nothing")

        // A practice budget (as Learn's practice keeps it in the library) is searched as the open budget.
        var practice = Self.sample
        practice["practice"] = ["task": "add-expense"]
        let (p, practiceRepository, practiceSnapshot) = try await open(practice, scene: "s14-practice")
        let ps = try await engineSession(p)
        defer { try? service.close(session: ps.session) }
        XCTAssertTrue(hits(try ask(ps, p, "maple")).contains { $0.kind == .transaction })
        let practiceAfter = try await practiceRepository.load()
        XCTAssertEqual(practiceAfter.revision, practiceSnapshot.revision, "practice untouched")

        // An empty library: no budget, only app and Learn.
        var none = environment
        none.scene = "s14-none"
        none.access = .noBudget
        none.budgetId = nil
        let empty = try service.open(context: none.context(handlers: SearchRoutes.handlerInfo), sources: nil, expectedToken: nil)
        defer { try? service.close(session: empty.session) }
        let start = try ask(empty, none, "")
        XCTAssertEqual(Set(start.groups.map(\.kind)).subtracting([.goTo, .learn]), [], "\(start.groups.map(\.kind))")
        // A budget's own forms need a budget: with none, "add expense" offers no Add transaction
        // (the engine's registry::WITHOUT_BUDGET); what opens without one is still found.
        let add = try ask(empty, none, "add expense")
        XCTAssertTrue(hits(add).allSatisfy { ![.transaction, .payee, .category, .account].contains($0.kind) }, "\(hits(add).map(\.key))")
        XCTAssertFalse(hits(add).contains { $0.destination?.key == "transactions.add" }, "\(hits(add).map(\.key))")
        for (text, key) in [("new budget", "library.create"), ("change language", "settings.language")] {
            XCTAssertTrue(hits(try ask(empty, none, text)).contains { $0.destination?.key == key }, "the app's own ways still found: \(text)")
        }
    }

    /// S14 and S06 on Welcome: with no budget open the engine marks the budget's sources
    /// unavailable (nothing private is read). That isn't a budget that couldn't be searched: no
    /// "can't be searched" notice, no "Try again", and no matches is a plain no matches. With a
    /// budget open, an unavailable source still is.
    func testS14WelcomeHasNoBudgetThatCouldntBeSearched() async throws {
        let (environment, _, _) = try await open(Self.sample, scene: "s14-welcome-open")
        var none = environment
        none.scene = "s14-welcome"
        none.access = .noBudget
        none.budgetId = nil
        none.token = ""
        let session = SearchSession(service: service)
        session.start(origin: SearchOrigin(tab: .budget, page: "welcome"), environment: none)
        defer { session.close() }
        XCTAssertFalse(session.budgetOpen)
        for text in ["add", "zzqxw"] {
            session.text = text
            try await until(text) { session.page?.request == session.request }
            let page = try XCTUnwrap(session.page)
            XCTAssertEqual(page.state(of: .budget), .unavailable, "the engine read no budget")
            XCTAssertEqual(page.unanswered(budgetOpen: session.budgetOpen), [], "\(text): nothing missing on Welcome")
        }
        session.close()

        let open = SearchSession(service: service)
        open.start(origin: SearchOrigin(tab: .budget, page: "budget"), environment: environment)
        defer { open.close() }
        XCTAssertTrue(open.budgetOpen)
        let unavailable = SearchPageWire(contract: 2, session: "s", request: 1, contextKey: "k", languageEpoch: 1,
                                         interpretation: SearchInterpretation(), best: nil, groups: [],
                                         sources: [SearchSourceStatus(source: .app, state: .complete), SearchSourceStatus(source: .budget, state: .unavailable)])
        XCTAssertEqual(unavailable.unanswered(budgetOpen: open.budgetOpen).map(\.source), [.budget], "an open budget that couldn't be read still says so")
        XCTAssertEqual(unavailable.unanswered(budgetOpen: false), [])
    }

    /// S06 on Welcome (the Android column's item): with no budget open there's nothing under
    /// Transactions or Budget (the engine lists no scopes and no rows there), so the sheet's chip
    /// row offers All, Go to and Learn only; with a budget open, every scope.
    func testS06WelcomeOffersOnlyTheScopesThatCanHoldSomething() async throws {
        let (environment, _, _) = try await open(Self.sample, scene: "s06-welcome-scopes-open")
        var none = environment
        none.scene = "s06-welcome-scopes"
        none.access = .noBudget
        none.budgetId = nil
        none.token = ""
        let welcome = SearchSession(service: service)
        welcome.start(origin: SearchOrigin(tab: .budget, page: "welcome"), environment: none)
        defer { welcome.close() }
        XCTAssertEqual(SearchSheet.scopes(budgetOpen: welcome.budgetOpen), [.all, .goTo, .learn])
        // What the two left out would have shown: nothing (asked in a scene of its own, as the
        // session above holds this one).
        none.scene = "s06-welcome-scopes-engine"
        let empty = try service.open(context: none.context(handlers: SearchRoutes.handlerInfo), sources: nil, expectedToken: nil)
        defer { try? service.close(session: empty.session) }
        for scope in [SearchScope.transactions, .budget] {
            for text in ["", "maple", "groceries", "add"] {
                let page = try ask(empty, none, text, scope: scope)
                XCTAssertTrue(page.groups.filter { $0.kind.scope == scope }.allSatisfy(\.hits.isEmpty), "\(scope) \(text)")
                XCTAssertFalse(hits(page).contains { $0.kind == .transaction || $0.kind == .category || $0.kind == .account }, "\(scope) \(text)")
            }
        }
        let open = SearchSession(service: service)
        open.start(origin: SearchOrigin(tab: .budget, page: "budget"), environment: environment)
        defer { open.close() }
        XCTAssertEqual(SearchSheet.scopes(budgetOpen: open.budgetOpen), SearchScope.allCases)
    }

    // MARK: S15 Performance

    /// S15 on iPhone, opt-in (TEST_RUNNER_URBUDGET_S15=1, the 50,000-transaction workload): the
    /// first cold budget result, warm typing through the session, a superseded keystroke's
    /// cancellation, the refresh after an edit, typing while a save lands, and the app's memory
    /// with the register's index and search's session both open. Printed as `search-s15 {json}`.
    func testS15SearchOnTheWorkload() async throws {
        let env = ProcessInfo.processInfo.environment
        guard env["URBUDGET_S15"] == "1" else { throw XCTSkip("Opt-in: set TEST_RUNNER_URBUDGET_S15=1.") }
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let path = env["URBUDGET_SEARCH_WORKLOAD"] ?? root.appendingPathComponent("crates/target/search-workload/workload.json").path
        let document = try JSON.parse(Data(contentsOf: URL(fileURLWithPath: path)))
        let keystrokes = document["keystrokes"].array.map(\.string)
        let clock = ContinuousClock()
        func ms(_ d: Duration) -> Double { Double(d.components.seconds) * 1000 + Double(d.components.attoseconds) / 1e15 }
        let memoryBefore = Self.footprint()
        var (environment, repository, snapshot) = try await open(document["budget"], scene: "s15", today: Dates.today, viewMonth: String(Dates.today.prefix(7)))
        let memoryImported = Self.footprint()

        // Cold: open, then the first budget result.
        let cold = clock.now
        let opened = try service.open(context: environment.context(handlers: SearchRoutes.handlerInfo), sources: nil, expectedToken: environment.token)
        var first: Double?
        var appFirst: Double?
        for _ in 0..<2_000 {
            let page = try ask(opened, environment, "maple")
            if appFirst == nil, !page.groups.filter({ [.goTo, .learn].contains($0.kind) }).isEmpty || page.best != nil { appFirst = ms(clock.now - cold) }
            if page.state(of: .budget) == .complete, page.groups.contains(where: { $0.kind == .transactions || $0.kind == .payees }) {
                first = ms(clock.now - cold); break
            }
            try await Task.sleep(for: .milliseconds(5))
        }
        defer { try? service.close(session: opened.session) }
        let memorySession = Self.footprint()
        // The register's index too, as with Transactions open beside search.
        let prepared = try matcher.prepare(expectedToken: snapshot.revision)
        defer { try? matcher.release(handle: prepared.handle) }
        let index = RegisterIndex(budget: try XCTUnwrap(snapshot.budget))
        let memoryBoth = Self.footprint()

        // Warm typing, each keystroke a request.
        var warm: [Double] = []
        for pass in 0..<3 {
            for keys in keystrokes {
                let t = clock.now
                _ = try ask(opened, environment, keys)
                if pass > 0 { warm.append(ms(clock.now - t)) }
            }
        }
        // Cancellation: a superseded request (an older number) is refused, not answered.
        request += 1
        let older = request
        request += 1
        _ = try ask(opened, environment, "maple market")
        var refusedOld = false
        do {
            _ = try service.query(context: environment.context(handlers: SearchRoutes.handlerInfo),
                                  request: SearchRequestWire(session: opened.session, request: older, text: "map"))
        } catch {
            refusedOld = SearchContract.Failure(error) == .staleRequest
        }
        // Refresh after an edit, then the first answer under the new key.
        var refresh: [Double] = []
        for edit in 0..<5 {
            var row = try XCTUnwrap(snapshot.budget).rows("transactions")[edit * 991]
            row["memo"] = .string("S15 edit \(edit)")
            try EngineEdits.elsewhere(["transactions": ["upsert": [row], "delete": []]], at: snapshot)
            snapshot = try await repository.load()
            environment.token = snapshot.revision
            let t = clock.now
            _ = try service.refresh(session: opened.session, context: environment.context(handlers: SearchRoutes.handlerInfo), expectedToken: snapshot.revision)
            for _ in 0..<2_000 {
                if try ask(opened, environment, "maple").state(of: .budget) == .complete { break }
                try await Task.sleep(for: .milliseconds(5))
            }
            refresh.append(ms(clock.now - t))
        }
        // Typing while a save lands.
        final class Flag: @unchecked Sendable {
            private let lock = NSLock(); private var value = false
            var isSet: Bool { lock.lock(); defer { lock.unlock() }; return value }
            func set() { lock.lock(); value = true; lock.unlock() }
        }
        var duringSave: [Double] = []
        var next = 0
        for save in 0..<5 {
            var row = try XCTUnwrap(snapshot.budget).rows("transactions")[save * 1_013 + 7]
            row["memo"] = .string("S15 save \(save)")
            let patch: JSON = ["transactions": ["upsert": [row], "delete": []]]
            let flag = Flag(), at = snapshot
            DispatchQueue.global(qos: .userInitiated).async { try? EngineEdits.elsewhere(patch, at: at); flag.set() }
            while !flag.isSet {
                let t = clock.now
                _ = try? ask(opened, environment, keystrokes[next % keystrokes.count])
                next += 1
                duringSave.append(ms(clock.now - t))
            }
            snapshot = try await repository.load()
            environment.token = snapshot.revision
            _ = try service.refresh(session: opened.session, context: environment.context(handlers: SearchRoutes.handlerInfo), expectedToken: snapshot.revision)
        }
        let memoryEnd = Self.footprint()
        _ = index.entries.count

        func percentile(_ sorted: [Double], _ p: Double) -> Double { sorted[max(0, Int((p * Double(sorted.count)).rounded(.up)) - 1)] }
        func stats(_ values: [Double]) -> [String: Double] {
            let sorted = values.sorted()
            guard !sorted.isEmpty else { return [:] }
            return ["n": Double(sorted.count), "p50": (percentile(sorted, 0.5) * 10).rounded() / 10, "p95": (percentile(sorted, 0.95) * 10).rounded() / 10,
                    "max": ((sorted.last ?? 0) * 10).rounded() / 10]
        }
        let mb = { (bytes: UInt64) in (Double(bytes) / 1_048_576 * 10).rounded() / 10 }
        let result: [String: Any] = [
            "transactions": try XCTUnwrap(snapshot.budget).rows("transactions").count,
            "coldFirstBudgetResultMs": first ?? -1, "coldFirstAppResultMs": appFirst ?? -1,
            "warm": stats(warm), "refreshAfterEdit": stats(refresh), "duringSave": stats(duringSave),
            "staleRequestRefused": refusedOld,
            "footprintMB": ["start": mb(memoryBefore), "imported": mb(memoryImported), "searchSession": mb(memorySession),
                            "searchAndRegister": mb(memoryBoth), "end": mb(memoryEnd)],
        ]
        let data = try JSONSerialization.data(withJSONObject: result, options: [.sortedKeys])
        print("search-s15 \(String(decoding: data, as: UTF8.self))")
        if let out = env["URBUDGET_S15_OUT"] { try data.write(to: URL(fileURLWithPath: out)) }
        XCTAssertNotNil(first, "a first budget result")
        XCTAssertTrue(refusedOld, "a superseded request is refused")
    }

    /// The process's physical footprint, as Xcode's memory gauge and jetsam count it.
    private static func footprint() -> UInt64 {
        var info = task_vm_info_data_t()
        var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<integer_t>.size)
        let result = withUnsafeMutablePointer(to: &info) {
            $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count) }
        }
        return result == KERN_SUCCESS ? info.phys_footprint : 0
    }
}

/// Engine work a test runs when it chooses (`SearchSession`'s runner), last first.
private final class HeldWork: @unchecked Sendable {
    private let lock = NSLock()
    private var work: [@Sendable () -> Void] = []
    func add(_ item: @escaping @Sendable () -> Void) { lock.lock(); work.append(item); lock.unlock() }
    func takeLast() -> (@Sendable () -> Void)? { lock.lock(); defer { lock.unlock() }; return work.popLast() }
    func takeFirst() -> (@Sendable () -> Void)? { lock.lock(); defer { lock.unlock() }; return work.isEmpty ? nil : work.removeFirst() }
    var count: Int { lock.lock(); defer { lock.unlock() }; return work.count }
    var isEmpty: Bool { count == 0 }
}

/// The engine's search, counting the session's refreshes.
private final class RefreshCount: SearchService, @unchecked Sendable {
    let inner: SearchService
    private let lock = NSLock()
    private var count = 0
    init(_ inner: SearchService) { self.inner = inner }
    var refreshes: Int { lock.withLock { count } }
    func open(context: SearchContextWire, sources: SearchClientSources?, expectedToken: String?) throws -> SearchOpened {
        try inner.open(context: context, sources: sources, expectedToken: expectedToken)
    }
    func query(context: SearchContextWire, request: SearchRequestWire) throws -> SearchPageWire { try inner.query(context: context, request: request) }
    func refresh(session: String, context: SearchContextWire, expectedToken: String?) throws -> SearchOpened {
        lock.withLock { count += 1 }
        return try inner.refresh(session: session, context: context, expectedToken: expectedToken)
    }
    func sources(session: String, sources: SearchClientSources) throws -> String { try inner.sources(session: session, sources: sources) }
    func resolve(session: String, context: SearchContextWire, destination: SearchDestinationWire) throws -> SearchResolved {
        try inner.resolve(session: session, context: context, destination: destination)
    }
    func close(session: String) throws { try inner.close(session: session) }
}

/// Accounts' shape for `testS12AResultPushedFromADrillDownLeavesTheStackAtRest`: a tab whose root
/// has the magnifier, and an account's register pushed on it as a value, each holding a place for
/// search's results.
private struct DrillDownStack: View {
    let passes: StackPasses
    @State private var path: [RegisterTarget]

    init(passes: StackPasses, account: String) {
        self.passes = passes
        _path = State(initialValue: [RegisterTarget(account: account)])
    }

    var body: some View {
        TabView {
            NavigationStack(path: $path) {
                Text(verbatim: "Accounts").searchResults(.accounts)
                    .toolbar { SearchBarButton(page: "accounts") }
                    .navigationDestination(for: RegisterTarget.self) { target in
                        let _ = passes.add()
                        TransactionsList(target: target)
                    }
            }
            .tabItem { Label { Text(verbatim: "Accounts") } icon: { Image(systemName: "building.columns") } }
        }
    }
}

/// How many times the stack made its register.
@MainActor private final class StackPasses {
    private(set) var count = 0
    func add() { count += 1 }
}
