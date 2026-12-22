import XCTest
@testable import UrBudget

/// Search UrBudget on iOS (Request 57): the route table against the shared registry, the session's
/// binding of replies, privacy and the background minute, the wire types, and the register's
/// search view. The engine's `search_*` commands aren't in this build's engine yet, so the session
/// runs against `SampleSearchService`, a contract-shaped stand-in.
final class SearchRoutesTests: XCTestCase {
    private func registry() throws -> JSON {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "search-destinations", withExtension: "json"))
        return try JSON.parse(Data(contentsOf: url))
    }

    /// Contract section 4: every destination whose platforms include iOS has a handler, or needs a
    /// capability this build lists as excluded (with why). A missing handler fails.
    func testEveryIOSDestinationHasAHandler() throws {
        let destinations = try registry()["destinations"].array
        XCTAssertGreaterThan(destinations.count, 100)
        var missing: [String] = []
        for destination in destinations where destination["platforms"].array.map(\.string).contains("ios") {
            let key = destination.text("id")
            if SearchRoutes.handler(key) == nil && SearchRoutes.excluded[key] == nil { missing.append(key) }
        }
        XCTAssertEqual(missing, [], "iOS destinations without a handler")
    }

    /// No handler for a key the registry doesn't give iOS, and no key twice.
    func testHandlersAreRegistryKeysForIOS() throws {
        let ios = Set(try registry()["destinations"].array.filter { $0["platforms"].array.map(\.string).contains("ios") }.map { $0.text("id") })
        let keys = SearchRoutes.handlers.map(\.key)
        XCTAssertEqual(Set(keys).count, keys.count, "a key is handled twice")
        XCTAssertEqual(Set(keys).subtracting(ios), [], "handlers for keys iOS doesn't have")
    }

    /// Every capability a destination needs is one this build has or one listed as excluded.
    func testCapabilitiesAreKnown() throws {
        let known = Set(try registry()["capabilities"].array.map(\.string))
        XCTAssertTrue(Set(SearchRoutes.capabilities(signedIn: true)).isSubset(of: known))
    }

    /// Every handler has a title in the app's language, and actions open forms (never run).
    func testHandlersHaveTitlesAndActionsAreForms() throws {
        let destinations = try registry()["destinations"].array
        for handler in SearchRoutes.handlers {
            XCTAssertFalse(handler.title.isEmpty, handler.key)
        }
        for destination in destinations where destination.text("kind") == "action" && destination["platforms"].array.map(\.string).contains("ios") {
            let key = destination.text("id")
            guard let handler = SearchRoutes.handler(key) else { continue }
            switch handler.target {
            case .form, .budget, .page, .learn, .register: break
            default: XCTFail("\(key) is an action but opens \(handler.target)")
            }
        }
    }

    /// Records open from ids: the register a destination opens. Ids present are the whole
    /// membership, `[]` an empty view; focus is inspection only.
    func testRegisterDestinations() {
        let budget: JSON = ["accounts": [["id": "checking", "name": "Checking"]]]
        var args = SearchDestinationArgs()
        args.transactionIds = []
        let empty = SearchResultPage.register(.query, args: args, budget: budget)
        XCTAssertEqual(empty.scope, [])
        XCTAssertTrue(empty.transient)
        args.transactionIds = ["small", "mixed"]
        args.accountId = "checking"
        let some = SearchResultPage.register(.query, args: args, budget: budget)
        XCTAssertEqual(some.scope, ["small", "mixed"])
        XCTAssertEqual(some.account, "checking")
        var focus = SearchDestinationArgs()
        focus.transactionId = "mixed"
        focus.lineKeys = ["mixed:0"]
        let focused = SearchResultPage.register(.focus, args: focus, budget: budget)
        XCTAssertEqual(focused.focus, "mixed")
        XCTAssertEqual(focused.focusLines, ["mixed:0"])
        XCTAssertNil(focused.scope, "focus is the whole register, scrolled to the receipt")
        XCTAssertTrue(focused.only.isEmpty, "focus never selects")
        // An account that's gone opens all accounts.
        var gone = SearchDestinationArgs()
        gone.accountId = "closed-elsewhere"
        XCTAssertEqual(SearchResultPage.register(.account, args: gone, budget: budget).account, "")
    }

    /// See all (Request 57): the engine sends words and chips, no ids. The words go to the search
    /// field as typed, the chips the register has a control for become it, the rest go to the
    /// matcher; Needs a category's See all arrives with a date chip ending on the day.
    func testSeeAllOpensItsWordsAndChips() {
        var args = SearchDestinationArgs()
        args.text = "payee:maple >20"
        args.filters = [.needsCategory, .dateRange(from: "2026-11-28", to: "2026-12-17"), .payeeIs(payee: "Maple"), .outflow]
        let all = SearchResultPage.register(.query, args: args, budget: nil)
        XCTAssertNil(all.scope, "words and chips, not ids")
        XCTAssertTrue(all.transient)
        XCTAssertEqual(all.search, "payee:maple >20")
        XCTAssertEqual(all.category, NeedsCategory)
        XCTAssertEqual(all.from, "2026-11-28")
        XCTAssertEqual(all.through, "2026-12-17")
        XCTAssertEqual(all.chips, [.payeeIs(payee: "Maple"), .outflow])
        XCTAssertEqual(all.chips.compactMap(\.registerTerm), [.payee("Maple", exact: true), .kind("outflow", scope: nil)])
        var filter = RegisterIndex.Filter(category: all.category, from: all.from, through: all.through, search: all.search)
        filter.terms = all.chips.compactMap(\.registerTerm)
        let query = RegisterMatchQuery.make(filter)
        XCTAssertEqual(query?.text, "payee:maple >20")
        XCTAssertEqual(query?.terms, [.categorization, .payee("Maple", exact: true), .kind("outflow", scope: nil)])
        XCTAssertEqual(query?.dates, RegisterDates(preset: "custom", from: "2026-11-28", to: "2026-12-17"))
        // A second category rides along; a child keeps its id, plain its own key.
        args = SearchDestinationArgs()
        args.filters = [.category(categoryId: "food", subcategoryId: "fruit", plain: false), .category(categoryId: "home", subcategoryId: nil, plain: true)]
        let two = SearchResultPage.register(.query, args: args, budget: nil)
        XCTAssertEqual(two.category, "food")
        XCTAssertEqual(two.subcategory, "fruit")
        XCTAssertEqual(two.chips.compactMap(\.registerTerm), [.category(value: "", id: "home", subcategory: RegisterTerm.Subcategory.none, detail: nil)])
        // No ids, words or chips: an empty view, never the whole register.
        XCTAssertEqual(SearchResultPage.register(.query, args: SearchDestinationArgs(), budget: nil).scope, [])
    }

    /// A Needs-a-category count opens exactly what was counted: its ids, or the chip with a
    /// range ending on its day (the matcher's `categorization` term covers every date, ad962d95).
    func testNeedsCategoryCountOpensWhatWasCounted() {
        var ids = SearchDestinationArgs()
        ids.transactionIds = ["a", "b"]
        let counted = SearchResultPage.register(.needsCategory, args: ids, budget: nil)
        XCTAssertEqual(counted.category, NeedsCategory)
        XCTAssertEqual(counted.scope, ["a", "b"])
        var day = SearchDestinationArgs()
        day.to = "2026-12-17"
        let through = SearchResultPage.register(.needsCategory, args: day, budget: nil)
        XCTAssertEqual(through.through, "2026-12-17")
        XCTAssertEqual(through.from, "")
        XCTAssertNil(through.scope)
    }
}

@MainActor
final class SearchSessionTests: XCTestCase {
    private let sample: JSON = {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .appendingPathComponent("../../shared/fixtures/search-sample.json")
        return (try? JSON.parse(Data(contentsOf: url))) ?? [:]
    }()

    private func environment(token: String = "t1", budget: String = "b1", hide: Bool = false, language: String = "en") -> SearchEnvironment {
        SearchEnvironment(scene: "main", profile: "local", budgetId: budget, token: token, access: .open, language: language,
                          hideAmounts: hide, viewMonth: "2026-12", today: "2026-12-17")
    }

    private func make() -> (SearchSession, SampleSearchService) {
        let service = SampleSearchService(budget: sample)
        let session = SearchSession(service: service, run: { $0() })
        return (session, service)
    }

    /// Lets the replies hop back to the main actor. Yields alone don't: on the iOS 27 simulator the
    /// session's `Task { @MainActor in … }` replies waited behind them, so a page never came; a
    /// short sleep lets the main actor run them, and each reply's next hop.
    private func settle() async {
        for _ in 0..<3 {
            for _ in 0..<20 { await Task.yield() }
            try? await Task.sleep(for: .milliseconds(20))
        }
    }

    private let origin = SearchOrigin(tab: .budget, page: "budget")

    func testOpenFailureCanRetryInTheSameBudget() async {
        let (session, service) = make()
        service.failNextOpen = "SEARCH_UNAVAILABLE"
        session.start(origin: origin, environment: environment())
        await settle()
        guard case .unavailable = session.status else { return XCTFail("Expected the initial open to fail") }
        session.text = "maple"
        session.retry(environment())
        await settle()
        XCTAssertEqual(session.status, .ready)
        XCTAssertNotNil(session.page?.best)
    }

    func testEnvironmentChangedWhileOpeningUsesTheLatestContext() async {
        let (session, service) = make()
        session.start(origin: origin, environment: environment())
        session.update(environment(token: "t2", hide: true))
        session.text = "maple"
        await settle()
        XCTAssertEqual(service.opens.count, 2)
        XCTAssertTrue(session.hideAmounts)
        XCTAssertEqual(session.status, .ready)
        XCTAssertNotNil(session.page?.best)
    }

    func testOpensAndAnswersTheLatestRequest() async {
        let (session, _) = make()
        session.start(origin: origin, environment: environment())
        await settle()
        XCTAssertEqual(session.status, .ready)
        session.text = "maple"
        await settle()
        let page = try? XCTUnwrap(session.page)
        XCTAssertEqual(page?.request, session.request)
        XCTAssertNotNil(page?.best, "a best match")
        XCTAssertEqual(page?.best?.choices.count, 2, "Maple Market and Maple Market Express to choose from")
        XCTAssertTrue(page?.groups.allSatisfy { $0.hits.count <= SearchContract.allGroupRows } ?? false, "three rows a group in All")
    }

    /// Contract section 1: a reply for another request, session, context key or language epoch is dropped.
    func testStaleRepliesAreDropped() async throws {
        let (session, _) = make()
        session.start(origin: origin, environment: environment())
        await settle()
        session.text = "maple"
        await settle()
        let current = try XCTUnwrap(session.page)
        var older = current
        older.request = current.request - 1
        XCTAssertFalse(session.accept(older), "an earlier request")
        var otherKey = current
        otherKey.contextKey = "other"
        XCTAssertFalse(session.accept(otherKey), "another context key")
        var otherEpoch = current
        otherEpoch.languageEpoch = current.languageEpoch + 1
        XCTAssertFalse(session.accept(otherEpoch), "another language epoch")
        var otherSession = current
        otherSession.session = "elsewhere"
        XCTAssertFalse(session.accept(otherSession), "another session")
        var superseded = current
        superseded.superseded = true
        XCTAssertFalse(session.accept(superseded), "a superseded reply")
        XCTAssertTrue(session.accept(current))
    }

    /// An edit (a new save token) refreshes: a new context key, and the words asked again.
    func testEditRefreshesWithANewContextKey() async throws {
        let (session, service) = make()
        session.start(origin: origin, environment: environment())
        await settle()
        session.text = "apples"
        await settle()
        let before = try XCTUnwrap(session.opened?.contextKey)
        let asked = service.requests.count
        session.update(environment(token: "t2"))
        await settle()
        let after = try XCTUnwrap(session.opened?.contextKey)
        XCTAssertNotEqual(before, after)
        XCTAssertGreaterThan(service.requests.count, asked, "asked again after the refresh")
        XCTAssertEqual(session.page?.contextKey, after)
        XCTAssertEqual(session.text, "apples", "the words stay")
    }

    /// Another budget or profile ends the search: nothing private stays.
    func testAnotherBudgetCloses() async {
        let (session, _) = make()
        session.start(origin: origin, environment: environment())
        await settle()
        session.text = "apples"
        await settle()
        session.update(environment(budget: "b2"))
        XCTAssertEqual(session.phase, .closed)
        XCTAssertEqual(session.text, "")
        XCTAssertNil(session.page)
        XCTAssertNil(session.opened)
    }

    /// Hiding amounts drops the page at once (memo excerpts can't stay) and asks again; reveals end.
    func testHidingAmountsDropsThePageAndReveals() async throws {
        let (session, _) = make()
        session.start(origin: origin, environment: environment())
        await settle()
        session.text = "cafe"
        await settle()
        let memo = session.page?.groups.first { $0.kind == .transactions }?.hits.first ?? session.page?.best
        XCTAssertEqual(memo?.fields.matched, .memo)
        XCTAssertNotNil(memo?.fields.excerpt, "the memo shows while amounts show")
        session.toggleReveal("x")
        session.update(environment(hide: true))
        XCTAssertFalse(session.isRevealed("x"))
        await settle()
        let hidden = try XCTUnwrap(session.page?.best, "a best match while amounts are hidden")
        XCTAssertEqual(hidden.fields.matched, .memo)
        XCTAssertNil(hidden.fields.excerpt, "no memo text while amounts are hidden")
        XCTAssertEqual(SearchWords.detail(hidden, budget: sample, hidden: true).contains(String(localized: "Matched memo")), true)
    }

    /// Plan section 6: covered when the app leaves the front, reveals ended; back within the
    /// minute it uncovers once checked; past it, or for another budget, it ends.
    func testCoverAndTheBackgroundMinute() async {
        let (session, _) = make()
        let start = Date(timeIntervalSince1970: 1_000_000)
        session.start(origin: origin, environment: environment())
        await settle()
        session.text = "apples"
        session.toggleReveal("answer")
        session.cover(at: start)
        XCTAssertTrue(session.covered)
        XCTAssertFalse(session.isRevealed("answer"))
        XCTAssertTrue(session.uncover(at: start.addingTimeInterval(59), environment: environment()))
        XCTAssertFalse(session.covered)
        XCTAssertEqual(session.text, "apples")

        session.cover(at: start)
        XCTAssertFalse(session.expired(at: start.addingTimeInterval(60)))
        XCTAssertTrue(session.expired(at: start.addingTimeInterval(61)))
        XCTAssertFalse(session.uncover(at: start.addingTimeInterval(61), environment: environment()))
        XCTAssertEqual(session.phase, .closed)
        XCTAssertEqual(session.text, "")

        session.start(origin: origin, environment: environment())
        await settle()
        session.cover(at: start)
        XCTAssertFalse(session.uncover(at: start.addingTimeInterval(5), environment: environment(budget: "b2")), "another budget ends it")
    }

    /// Back from a result: the same words, scope and group, and Close gives back where it was opened.
    func testReturnKeepsTheSearch() async {
        let (session, _) = make()
        session.start(origin: SearchOrigin(tab: .reports, page: "reports"), environment: environment())
        await settle()
        session.text = "maple"
        session.scope = .transactions
        session.expand(.transactions)
        await settle()
        session.anchor = "transaction:mixed"
        session.openedResult()
        XCTAssertEqual(session.phase, .showingResult)
        session.start(origin: SearchOrigin(tab: .budget, page: "budget"), environment: environment())
        XCTAssertEqual(session.phase, .open)
        XCTAssertEqual(session.text, "maple")
        XCTAssertEqual(session.scope, .transactions)
        XCTAssertEqual(session.expanded, .transactions)
        XCTAssertEqual(session.anchor, "transaction:mixed")
        XCTAssertEqual(session.origin?.tab, .reports, "the first origin is kept for Close")
    }

    /// Engine errors are told apart by their untranslated prefixes.
    func testFailuresByPrefix() {
        XCTAssertEqual(SearchContract.Failure(AppError("x", code: "SEARCH_NO_SESSION")), .noSession)
        XCTAssertEqual(SearchContract.Failure(AppError("x", code: "SEARCH_STALE_REQUEST")), .staleRequest)
        XCTAssertEqual(SearchContract.Failure(AppError("x", code: "SEARCH_STALE_CONTEXT")), .staleContext)
        XCTAssertEqual(SearchContract.Failure(AppError("x", code: "SEARCH_VERSION")), .version)
        XCTAssertEqual(SearchContract.Failure(AppError("disk")), .other)
    }

    /// A lost session (the engine let it go) opens a new one and asks the same words again.
    func testNoSessionReopens() async {
        let (session, service) = make()
        session.start(origin: origin, environment: environment())
        await settle()
        session.text = "maple"
        await settle()
        if let id = session.opened?.session { try? service.close(session: id) }
        session.text = "apples"
        await settle()
        XCTAssertEqual(session.status, .ready)
        XCTAssertEqual(session.text, "apples")
        XCTAssertEqual(session.page?.session, session.opened?.session)
    }

    /// Search's words and ids are never in the scene's saved state: the session lives in memory.
    func testNothingIsWrittenToDefaults() async {
        let (session, _) = make()
        let before = UserDefaults.standard.dictionaryRepresentation().keys.count
        session.start(origin: origin, environment: environment())
        await settle()
        session.text = "secret memo words"
        await settle()
        session.close()
        let after = UserDefaults.standard.dictionaryRepresentation()
        XCTAssertEqual(after.keys.count, before)
        XCTAssertFalse(after.values.contains { "\($0)".contains("secret memo words") })
    }
}

/// The answers' words come from the sentence ids, masked before they're drawn.
final class SearchWordsTests: XCTestCase {
    func testSpentAcrossMasksWhileHidden() {
        let answer = SearchAnswer(intent: .spending, subject: SearchSubject(kind: "category", categoryId: "food"),
                                  period: SearchPeriod(from: "2026-12-01", to: "2026-12-31", rule: "thisMonth"), asOf: "2026-12-17",
                                  figures: [SearchFigure(role: "spent", amount: 6420), SearchFigure(role: "count", count: 3)], summary: "spentAcross")
        let shown = SearchWords.answer(answer, currency: "SAR", budget: nil, masked: false)
        XCTAssertTrue(shown.shown.contains(exactMoney(6420, "SAR")), shown.shown)
        XCTAssertTrue(shown.shown.contains("3"))
        let masked = SearchWords.answer(answer, currency: "SAR", budget: nil, masked: true)
        XCTAssertFalse(masked.shown.contains(exactMoney(6420, "SAR")))
        XCTAssertTrue(masked.shown.contains(AmountPrivacy.mask))
        XCTAssertTrue(masked.spoken.contains(String(localized: "Amount hidden")))
    }

    /// Counted words agree with their number in English, from the catalog's plural forms.
    func testCountsAgreeWithTheirNumbers() {
        func words(_ summary: String, _ figures: [SearchFigure]) -> String {
            SearchWords.answer(SearchAnswer(intent: .spending, asOf: "2026-12-17", figures: figures, summary: summary),
                               currency: "USD", budget: nil, masked: false).shown
        }
        let attention = words("attention", [SearchFigure(role: "needsCategory", count: 1), SearchFigure(role: "overdueBills", count: 2),
                                            SearchFigure(role: "unapproved", count: 3), SearchFigure(role: "loanRepairs", count: 1)])
        XCTAssertEqual(attention, "1 needs a category · 2 overdue bills · 3 need approval · 1 loan to review")
        XCTAssertTrue(words("spentAcross", [SearchFigure(role: "spent", amount: 2000), SearchFigure(role: "count", count: 1)]).hasSuffix("spent across 1 transaction"))
        XCTAssertTrue(words("spentAcross", [SearchFigure(role: "spent", amount: 2000), SearchFigure(role: "count", count: 2)]).hasSuffix("spent across 2 transactions"))
        XCTAssertEqual(String(localized: "\(1) filters on"), "1 filter on")
        XCTAssertEqual(String(localized: "\(1) of these transactions are no longer in the budget.", locale: .app), "1 of these transactions is no longer in the budget.")
    }

    func testPeriodShowsBothEndpoints() {
        let words = SearchWords.period(SearchPeriod(from: "2026-11-01", to: "2026-11-30", rule: "lastMonth"))
        XCTAssertTrue(words.contains(Dates.shortDay("2026-11-01")))
        XCTAssertTrue(words.contains(Dates.shortDay("2026-11-30")))
    }

    func testUnknownSentenceIsNeverEnglishFromTheEngine() {
        let answer = SearchAnswer(intent: .unknown, asOf: "2026-12-17", figures: [], summary: "Some engine prose")
        XCTAssertFalse(SearchWords.answer(answer, currency: "SAR", budget: nil, masked: false).shown.contains("prose"))
    }

    /// A suggested account or category filter names what it keeps, from the budget; one the budget
    /// doesn't name is left out rather than offered as a bare "Only".
    func testASuggestedFilterNamesWhatItKeeps() {
        let budget: JSON = ["accounts": [["id": "checking", "name": "Checking"]], "categories": [["id": "food", "name": "Food"]]]
        let account = SearchSuggestion.filter(.account(accountId: "checking"), phrase: "checking")
        XCTAssertEqual(SearchWords.suggestion(account, monthFirst: false, budget: budget), "Only Checking")
        XCTAssertNil(SearchWords.suggestion(account, monthFirst: false, budget: nil))
        let food = SearchSuggestion.filter(.category(categoryId: "food", subcategoryId: nil, plain: false), phrase: "food")
        XCTAssertEqual(SearchWords.suggestion(food, monthFirst: false, budget: budget), "Only Food")
        let gone = SearchSuggestion.filter(.category(categoryId: "gone", subcategoryId: nil, plain: false), phrase: "gone")
        XCTAssertNil(SearchWords.suggestion(gone, monthFirst: false, budget: budget))
        XCTAssertEqual(SearchWords.suggestion(.filter(.inflow, phrase: "income"), monthFirst: false, budget: nil), "Only Money in")
    }

    /// Scheduled transactions are "Scheduled" here, as More and Go to name them.
    func testScheduledTransactionsGroupIsScheduled() {
        XCTAssertEqual(SearchWords.group(.bills), "Scheduled")
    }
}

/// What the search sheet says when: no "couldn't be searched" while a source is still loading,
/// and one way to every matching transaction.
final class SearchSheetRulesTests: XCTestCase {
    private func page(_ groups: [SearchGroup] = [], _ sources: [SearchSourceStatus]) -> SearchPageWire {
        SearchPageWire(contract: 2, session: "s", request: 1, contextKey: "k", languageEpoch: 1,
                       interpretation: SearchInterpretation(), best: nil, groups: groups, sources: sources)
    }

    func testNoMatchesWaitsForASourceStillLoading() {
        let waiting = SearchGroup(kind: .transactions, hits: [], total: nil, more: false, state: .loading, seeAll: nil)
        let loading = page([waiting], [SearchSourceStatus(source: .app, state: .complete), SearchSourceStatus(source: .budget, state: .loading)])
        XCTAssertFalse(SearchSheet.showsNoMatches(loading, budgetOpen: true), "Searching your budget… says it alone")
        let partial = page([], [SearchSourceStatus(source: .app, state: .complete), SearchSourceStatus(source: .budget, state: .partial)])
        XCTAssertTrue(SearchSheet.showsNoMatches(partial, budgetOpen: true), "No matches so far, with Try again")
        let done = page([], [SearchSourceStatus(source: .app, state: .complete), SearchSourceStatus(source: .budget, state: .complete)])
        XCTAssertTrue(SearchSheet.showsNoMatches(done, budgetOpen: true))
        // With no budget open its sources aren't waited for: there's nothing of it to search.
        XCTAssertTrue(SearchSheet.showsNoMatches(loading, budgetOpen: false))
        let learning = page([], [SearchSourceStatus(source: .learn, state: .loading)])
        XCTAssertFalse(SearchSheet.showsNoMatches(learning, budgetOpen: false))
    }

    func testSeeAllTransactionsStandsInForShowAll() {
        let all = SearchDestinationWire(key: "transactions.register")
        var transactions = SearchGroup(kind: .transactions, hits: [], total: 40, more: true, state: .complete, seeAll: all)
        XCTAssertFalse(SearchSheet.offersShowAll(transactions), "See all 40 matching transactions is there")
        transactions.seeAll = nil
        XCTAssertTrue(SearchSheet.offersShowAll(transactions))
        var payees = SearchGroup(kind: .payees, hits: [], total: 9, more: true, state: .complete, seeAll: nil)
        XCTAssertTrue(SearchSheet.offersShowAll(payees))
        payees.more = false
        XCTAssertFalse(SearchSheet.offersShowAll(payees))
    }
}

/// The register's search view and the wire it reads.
final class SearchRegisterTests: XCTestCase {
    private let sample: JSON = {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .appendingPathComponent("../../shared/fixtures/search-sample.json")
        return (try? JSON.parse(Data(contentsOf: url))) ?? [:]
    }()

    /// A register search opened is narrowed by its view or its chips with none of the register's
    /// own filters on: the filter line names them all the same.
    func testSearchsViewAndChipsGetTheFilterLine() {
        XCTAssertFalse(TransactionsList.namesFilters(RegisterTarget(), dated: false, active: 0))
        XCTAssertTrue(TransactionsList.namesFilters(RegisterTarget(scope: ["a", "b"]), dated: false, active: 0))
        XCTAssertTrue(TransactionsList.namesFilters(RegisterTarget(scope: []), dated: false, active: 0), "an empty view is one too")
        XCTAssertTrue(TransactionsList.namesFilters(RegisterTarget(chips: [.payeeIs(payee: "Maple Market")]), dated: false, active: 0))
        XCTAssertTrue(TransactionsList.namesFilters(RegisterTarget(), dated: true, active: 0))
        XCTAssertTrue(TransactionsList.namesFilters(RegisterTarget(), dated: false, active: 2))
    }

    /// README: "On iOS an empty `only` set returned all five receipts. Carry an explicit empty scope."
    func testEmptyScopeIsAnEmptyView() {
        let index = RegisterIndex(budget: sample)
        XCTAssertEqual(index.matching(RegisterIndex.Filter()).count, 5)
        XCTAssertEqual(index.matching(RegisterIndex.Filter(only: [])).count, 5, "the assistant's `only` stays as it was")
        XCTAssertEqual(index.matching(RegisterIndex.Filter(scope: [])).count, 0)
    }

    /// Ids are the membership; the matcher's answer only narrows within them.
    func testScopeIsAuthoritative() {
        let index = RegisterIndex(budget: sample)
        let scoped = index.matching(RegisterIndex.Filter(scope: ["small", "mixed"]))
        XCTAssertEqual(Set(scoped.map(\.id)), ["small", "mixed"])
        func answer(_ receipts: Set<String>) -> RegisterMatched {
            RegisterMatched(key: receipts.sorted().joined(), revision: "r", receipts: receipts, lines: [:], schedules: [], count: receipts.count)
        }
        var narrowed = RegisterIndex.Filter(category: "home", scope: ["small", "mixed"])
        narrowed.matched = answer(["mixed", "credit"])
        XCTAssertEqual(index.matching(narrowed).map(\.id), ["mixed"])
        var none = RegisterIndex.Filter(search: "refund", scope: ["small", "mixed"])
        none.matched = answer(["credit"])
        XCTAssertEqual(index.matching(none).count, 0, "words never widen the scope")
    }

    /// README, last row: Savings shows one movement of 50 with both legs (the existing iOS logic).
    func testSavingsShowsOneMovement() {
        let index = RegisterIndex(budget: sample)
        let rows = index.matching(RegisterIndex.Filter(account: "savings"))
        XCTAssertEqual(rows.map(\.id), ["legs"])
        XCTAssertEqual(rows.first?.amount(for: "savings"), 5000)
    }

    /// The matcher's bitset (LSB first) and lines become ids and `{id}:{ordinal}` keys: `72.40`'s
    /// one receipt with its two contributing lines, as a contract-shaped reply says it.
    func testMatchesResolveToIdsAndLineKeys() {
        let ids = ["other", "small", "mixed", "credit", "legs"]
        let prepared = RegisterPrepared(handle: "h1", revision: "r", count: 5, ids: ids, schedules: [])
        let bits = RegisterMatches.base64([2], count: 5)
        let reply: JSON = ["handle": "h1", "count": 1, "receivingRows": 0, "members": .string(bits),
                           "lines": ["2": [0, 1]], "scheduleCount": 0, "scheduleMembers": "", "scheduleLines": [:]]
        let matches = RegisterMatches(json: reply)
        XCTAssertEqual(matches.members, [2])
        let resolved = matches.resolved(prepared)
        XCTAssertEqual(resolved.ids, ["mixed"])
        XCTAssertEqual(resolved.lineKeys["mixed"], ["mixed:0", "mixed:1"])
        // Bits past the eighth id land in the next byte.
        XCTAssertEqual(RegisterMatches.bits(RegisterMatches.base64([0, 8, 9], count: 10)), [0, 8, 9])
        XCTAssertEqual(RegisterMatches.bits(""), [])
    }

    /// The query's wire form: terms tagged by field, amounts in hundredths, unknown terms kept.
    func testQueryRoundTrips() throws {
        let text = #"{"dates":{"preset":"lastMonth"},"terms":[{"field":"payee","value":"Maple Market"},{"field":"amount","op":">","scope":"receipt","value":7240},{"field":"someday","x":1}],"text":"apples"}"#
        let query = try XCTUnwrap(RegisterQuery(json: try JSON.parse(Data(text.utf8))))
        XCTAssertEqual(query.terms.count, 3)
        XCTAssertEqual(CanonicalJSON.string(query.json), text)
    }
}
