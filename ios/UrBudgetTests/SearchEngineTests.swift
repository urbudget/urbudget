import XCTest
@testable import UrBudget

/// Search UrBudget on the real engine (Request 57): the iOS client's calls through
/// `urbudget_service` (`EngineSearchService`), its wire types, words and routes, on the review's
/// sample budget and the engine fixture opened in the test library. These are the iOS parts of
/// S07 and S09–S14 run against the engine, not the debug double.
@MainActor
final class SearchEngineTests: XCTestCase {
    private static func file(_ path: String) -> JSON {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../\(path)")
        return (try? JSON.parse(Data(contentsOf: url))) ?? [:]
    }
    private static let sample = file("shared/fixtures/search-sample.json")
    private static let engineFixture = file("shared/fixtures/search-engine.json")["budget"]

    private let service = EngineSearchService()
    private var request: UInt64 = 0

    /// A budget opened in the test library, as the app has it: its library id and saved revision.
    private func open(_ budget: JSON, scene: String = "engine-tests") async throws -> (environment: SearchEnvironment, repository: BudgetRepository, snapshot: BudgetSnapshot) {
        let repository = try await TestLibrary.repository()
        let snapshot = try await repository.importAsNew(Data(CanonicalJSON.string(budget).utf8))
        let id = BudgetStore.key(forDatabase: try XCTUnwrap(snapshot.identity))
        let environment = SearchEnvironment(scene: scene, profile: "", budgetId: id, token: snapshot.revision, access: .open,
                                            language: "en", hideAmounts: false, viewMonth: "2026-12", today: "2026-12-17")
        return (environment, repository, snapshot)
    }

    /// A session on `environment`, once its budget source is ready.
    private func session(_ environment: SearchEnvironment, sources: SearchClientSources? = nil) async throws -> SearchOpened {
        let context = environment.context(handlers: SearchRoutes.handlerInfo)
        let opened = try service.open(context: context, sources: sources, expectedToken: environment.token)
        guard environment.access == .open else { return opened }
        for _ in 0..<300 {
            let page = try ask(opened, environment, "")
            if page.sources.first(where: { $0.source == .budget })?.state == .complete { return opened }
            try await Task.sleep(for: .milliseconds(20))
        }
        XCTFail("the budget source never became complete")
        return opened
    }

    private func ask(_ opened: SearchOpened, _ environment: SearchEnvironment, _ text: String, scope: SearchScope = .all,
                     link: SearchQueryLink? = nil, filters: [SearchChip] = []) throws -> SearchPageWire {
        request += 1
        var wire = SearchRequestWire(session: opened.session, request: request, text: text, link: link, scope: scope)
        wire.filters = filters
        return try service.query(context: environment.context(handlers: SearchRoutes.handlerInfo), request: wire)
    }

    private func hits(_ page: SearchPageWire) -> [SearchHit] { Array(page.best.map { [$0] } ?? []) + page.groups.flatMap(\.hits) }

    /// S07 and S13 on iPhone: the typed question and the category's Spending this month give one
    /// answer, worded from the sentence id, routed by this app; Available from the same read.
    func testDecemberGroceriesBothPaths() async throws {
        let (environment, _, _) = try await open(Self.sample)
        let opened = try await session(environment)
        defer { try? service.close(session: opened.session) }

        let typed = try ask(opened, environment, "How much did I spend on groceries in December 2026?")
        XCTAssertEqual(typed.session, opened.session)
        XCTAssertEqual(typed.contextKey, opened.contextKey)
        let answer = try XCTUnwrap(typed.best?.answer)
        XCTAssertEqual(answer.summary, "spentAcross")
        XCTAssertEqual(answer.figures.first { $0.role == "spent" }?.amount, 6420)
        XCTAssertEqual(answer.lines.map(\.lineKey), ["small:0", "mixed:0", "credit:0"])
        let words = SearchWords.answer(answer, currency: "USD", budget: Self.sample, masked: false)
        XCTAssertTrue(words.shown.contains("64.20"), words.shown)
        XCTAssertEqual(answer.period?.from, "2026-12-01")
        XCTAssertEqual(answer.period?.to, "2026-12-31")
        // Its destination and its register view are this app's to open; the view is exactly the contributions.
        let best = try XCTUnwrap(typed.best)
        XCTAssertNotNil(best.destination.flatMap { SearchRoutes.handler($0.key) }, "\(String(describing: best.destination))")
        let view = try XCTUnwrap(best.related.first { $0.role == "register" }?.destination)
        let handler = try XCTUnwrap(SearchRoutes.handler(view.key))
        guard case .register(let opening) = handler.target else { return XCTFail("\(view.key) isn't a register") }
        let target = SearchResultPage.register(opening, args: view.args, budget: Self.sample)
        XCTAssertEqual(target.scope, ["small", "mixed", "credit"])

        // Path 2: the category row's Spending this month, run as its link.
        let row = try ask(opened, environment, "groceries")
        XCTAssertEqual(row.best?.key, "category:food")
        XCTAssertEqual(row.best?.fields.available, 13580)
        let link = try XCTUnwrap(row.best?.related.first { $0.role == "spendingThisMonth" }?.link)
        let linked = try XCTUnwrap(try ask(opened, environment, "", link: link).best?.answer)
        XCTAssertEqual(linked.figures, answer.figures)
        XCTAssertEqual(linked.transactions, answer.transactions)

        let left = try XCTUnwrap(try ask(opened, environment, "How much is left in groceries?").best?.answer)
        XCTAssertEqual(left.figures.first { $0.role == "available" }?.amount, 13580)
        XCTAssertTrue(SearchWords.answer(left, currency: "USD", budget: Self.sample, masked: false).shown.contains("135.80"))
    }

    /// S10 shown: ambiguity gives choices this app can open, and "Maple last month" offers
    /// November as a chip that finds Maple Market Express.
    func testChoicesAndThePeriodChip() async throws {
        let (environment, _, _) = try await open(Self.sample)
        let opened = try await session(environment)
        defer { try? service.close(session: opened.session) }
        let page = try ask(opened, environment, "Maple last month")
        guard case .period(let period, let phrase)? = page.suggestions.first(where: { if case .period = $0 { return true } else { return false } }) else {
            return XCTFail("no period suggestion: \(page.suggestions)")
        }
        XCTAssertEqual([period.from, period.to, phrase], ["2026-11-01", "2026-11-30", "last month"])
        XCTAssertNotNil(SearchWords.suggestion(.period(period, phrase: phrase), monthFirst: false, budget: Self.sample))
        let applied = try ask(opened, environment, "Maple", scope: .transactions, filters: [.dateRange(from: period.from, to: period.to)])
        XCTAssertEqual(applied.groups.first { $0.kind == .transactions }?.hits.map(\.key), ["transaction:other"])

        let (fixture, _, _) = try await open(Self.engineFixture, scene: "engine-tests-2")
        let second = try await session(fixture)
        defer { try? service.close(session: second.session) }
        let fuel = try XCTUnwrap(try ask(second, fixture, "How much did I spend on fuel last month?").best)
        XCTAssertEqual(fuel.kind, .choices)
        XCTAssertEqual(fuel.choices.map(\.fields.path), [["Everyday", "Fuel"], ["Travel", "Fuel"]])
    }

    /// S09 shown: the seven-day window on 17 December, worded by this app.
    func testBillsDueThisWeek() async throws {
        let (environment, _, _) = try await open(Self.engineFixture)
        let opened = try await session(environment)
        defer { try? service.close(session: opened.session) }
        let week = try XCTUnwrap(try ask(opened, environment, "What's due in the next 7 days?").best?.answer)
        XCTAssertEqual(week.summary, "billsDue")
        XCTAssertEqual(week.period?.from, "2026-12-17")
        XCTAssertEqual(week.period?.to, "2026-12-24")
        XCTAssertFalse(SearchWords.answer(week, currency: "USD", budget: Self.engineFixture, masked: false).shown.isEmpty)
    }

    /// S11: every destination the engine returns for these questions has an iOS handler, and the
    /// engine's own registry gives iOS exactly the keys this app handles or excludes.
    func testEveryDestinationTheEngineReturnsOpensHere() async throws {
        let registry = try NativeCore.service("search_registry", ["platform": "ios"])
        XCTAssertEqual(Int(registry.long("contract")), SearchContract.version)
        let ios = registry["destinations"].array.filter { $0["platforms"].array.map(\.string).contains("ios") }.map { $0.text("id") }
        XCTAssertEqual(ios.filter { SearchRoutes.handler($0) == nil && SearchRoutes.excluded[$0] == nil }, [], "engine keys without an iOS handler")
        XCTAssertEqual(Set(SearchRoutes.handlers.map(\.key)).subtracting(ios), [], "handlers for keys the engine doesn't give iOS")

        let (environment, _, _) = try await open(Self.engineFixture)
        let opened = try await session(environment)
        defer { try? service.close(session: opened.session) }
        var seen = 0
        for text in ["groceries", "maple", "visa", "mortgage", "vti", "rent", "reports", "how do i split a transaction", "What needs attention?",
                     "Which bills are short?", "When will I finish my mortgage?", "What do I owe this month?", "Where did that refund go?",
                     "How does groceries add up?", "How much is in checking?", "what does available mean", "theme"] {
            for hit in hits(try ask(opened, environment, text)) {
                let destinations = [hit.destination].compactMap { $0 } + hit.related.compactMap(\.destination) + hit.choices.compactMap(\.destination)
                for destination in destinations {
                    seen += 1
                    XCTAssertTrue(SearchRoutes.handler(destination.key) != nil || SearchRoutes.excluded[destination.key] != nil, "\(text): \(destination.key)")
                }
            }
        }
        XCTAssertGreaterThan(seen, 20)
    }

    /// S07-S10 shown: every answer the engine gives has this app's own sentence (never its
    /// subject-and-period fallback), every attention group has its own words, and every link
    /// under a row has words: its role's, or the title this app gives its destination.
    func testEveryAnswerAndLinkHasThisAppsWords() async throws {
        let questions = ["groceries", "maple", "visa", "mortgage", "rent", "How much did I spend on groceries in December 2026?",
                         "How much is left in groceries?", "How does groceries add up?", "How much is in checking?", "What needs attention?",
                         "Which bills are short?", "What's due in the next 7 days?", "When will I finish my mortgage?", "What do I owe this month?",
                         "What would Maple Market get today and why?", "Where did that refund go?", "Why is my card payment short?",
                         "Extra payment on my mortgage", "What is AAPL worth?", "How much did I spend on fuel last month?"]
        var answers = Set<String>()
        for (budget, scene) in [(Self.engineFixture, "words-fixture"), (Self.sample, "words-sample")] {
            let (environment, _, _) = try await open(budget, scene: scene)
            let opened = try await session(environment)
            defer { try? service.close(session: opened.session) }
            for text in questions {
                let rows = hits(try ask(opened, environment, text))
                for hit in rows + rows.flatMap(\.choices) {
                    if let answer = hit.answer {
                        answers.insert(answer.summary)
                        XCTAssertTrue(SearchWords.sentences.contains(answer.summary), "\(text): \(answer.summary)")
                        if answer.summary == "attention" {
                            for figure in answer.figures {
                                XCTAssertNotEqual(SearchWords.attentionKind(figure.role), String(localized: "to review"), "\(text): \(figure.role)")
                            }
                        }
                    }
                    for related in hit.related {
                        XCTAssertNotEqual(SearchWords.related(related), String(localized: "Open"), "\(text): \(related.role)")
                    }
                }
            }
        }
        XCTAssertGreaterThan(answers.count, 10, "\(answers.sorted())")
    }

    /// S12: only the latest request's page is shown; an edit refreshes with a new context key, and
    /// resolving a deleted record says so rather than opening it.
    func testFreshnessOnTheEngine() async throws {
        let (environment, repository, snapshot) = try await open(Self.sample)
        let session = SearchSession(service: service)
        session.start(origin: SearchOrigin(tab: .budget, page: "budget"), environment: environment)
        defer { session.close() }
        try await until { session.opened != nil }
        session.text = "map"
        session.text = "maple"
        try await until { session.page?.request == session.request && session.page.map { !$0.groups.isEmpty || $0.best != nil } == true }
        XCTAssertEqual(session.page?.request, session.request, "only the latest request's page")
        let key = session.opened?.contextKey

        // An edit elsewhere: a new revision, refreshed, a new context key.
        try EngineEdits.elsewhere(["name": "Renamed elsewhere"], at: snapshot)
        let moved = try await repository.load()
        var edited = environment
        edited.token = moved.revision
        session.update(edited)
        XCTAssertNotEqual(moved.revision, snapshot.revision)
        try await until { session.opened.map { !$0.contextKey.isEmpty && $0.contextKey != key } == true }

        // A destination for a receipt that's gone is refused at selection.
        let opened = try XCTUnwrap(session.opened)
        let destination = SearchDestinationWire(key: "transactions.focus", args: SearchDestinationArgs(transactionId: "no-such-receipt"))
        let resolved = try service.resolve(session: opened.session, context: edited.context(handlers: SearchRoutes.handlerInfo), destination: destination)
        XCTAssertFalse(resolved.valid)
    }

    /// S13 (scripts) and S14 (privacy) through this app's calls.
    func testScriptsPrivacyAndAccess() async throws {
        let (environment, repository, snapshot) = try await open(Self.sample)
        let opened = try await session(environment)
        defer { try? service.close(session: opened.session) }
        for (text, key) in [("بقالة", "transaction:small"), ("٧٢٫٤٠", "transaction:mixed"), ("ｍａｐｌｅ", "payee:Maple Market"), ("cafe", "transaction:other")] {
            XCTAssertTrue(hits(try ask(opened, environment, text)).contains { $0.key == key }, "\(text) didn't find \(key)")
        }
        // Hidden amounts: the memo matched, no excerpt. (One session per scene: its own scene.)
        var hidden = environment
        hidden.scene = "engine-tests-hidden"
        hidden.hideAmounts = true
        let masked = try await session(hidden)
        defer { try? service.close(session: masked.session) }
        let row = try XCTUnwrap(hits(try ask(masked, hidden, "apples")).first { $0.kind == .transaction })
        XCTAssertNil(row.fields.excerpt)
        XCTAssertEqual(row.fields.matched, .memo)

        // A budget a newer UrBudget holds: app and Learn results only.
        var newer = environment
        newer.scene = "engine-tests-newer"
        newer.access = .updateRequired
        let held = try service.open(context: newer.context(handlers: SearchRoutes.handlerInfo), sources: nil, expectedToken: nil)
        defer { try? service.close(session: held.session) }
        XCTAssertEqual(held.budget, .unavailable)
        for text in ["groceries", "How much did I spend on groceries?", "maple", "54.20"] {
            let page = try ask(held, newer, text)
            XCTAssertEqual(Set(page.groups.map(\.kind)).subtracting([.goTo, .learn]), [], text)
            XCTAssertNil(page.best?.answer, text)
            XCTAssertEqual(page.sources.first { $0.source == .budget }?.state, .unavailable, text)
        }
        // No budget: the same.
        var none = environment
        none.scene = "engine-tests-none"
        none.access = .noBudget
        none.budgetId = nil
        let empty = try service.open(context: none.context(handlers: SearchRoutes.handlerInfo), sources: nil, expectedToken: nil)
        defer { try? service.close(session: empty.session) }
        XCTAssertEqual(Set(try ask(empty, none, "maple").groups.map(\.kind)).subtracting([.goTo, .learn]), [])

        // Searching wrote nothing: the same saved revision.
        let after = try await repository.load()
        XCTAssertEqual(after.revision, snapshot.revision)
    }

    private func until(_ condition: () -> Bool, file: StaticString = #filePath, line: UInt = #line) async throws {
        for _ in 0..<500 {
            if condition() { return }
            try await Task.sleep(for: .milliseconds(10))
        }
        XCTFail("timed out", file: file, line: line)
    }
}
