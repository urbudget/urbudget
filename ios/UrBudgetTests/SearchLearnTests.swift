import XCTest
@testable import UrBudget

/// Help's "Search Learn" (Request 57): search opens on the Learn scope, asks with it, and its
/// starting points are registered destinations.
@MainActor
final class SearchLearnTests: XCTestCase {
    private let sample: JSON = {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .appendingPathComponent("../../docs/plans/2026-12-17-search-review/search-sample.json")
        return (try? JSON.parse(Data(contentsOf: url))) ?? [:]
    }()

    func testHelpOpensSearchOnLearn() async {
        let service = SampleSearchService(budget: sample)
        let host = SearchHost(service: service)
        host.environment = {
            SearchEnvironment(scene: "main", profile: "local", budgetId: "b1", token: "t1", access: .open, language: "en",
                              hideAmounts: false, viewMonth: "2026-12", today: "2026-12-17")
        }
        XCTAssertTrue(host.begin(page: "budget", scope: .learn))
        XCTAssertEqual(host.session.scope, .learn)
        XCTAssertEqual(host.session.text, "", "no words are carried from Help")
        XCTAssertEqual(host.session.origin?.page, "budget")
        for _ in 0..<200 {
            if service.requests.last?.scope == .learn { break }
            try? await Task.sleep(for: .milliseconds(10))
        }
        XCTAssertEqual(service.requests.last?.scope, .learn, "the engine is asked in Learn")
        host.session.close()
    }

    /// On the engine, with no budget open: Learn answers alone, and everything it gives opens here.
    func testLearnOnTheEngine() async throws {
        // The native services, as the app starts them: run alone, nothing else has.
        _ = try await TestLibrary.repository()
        let service = EngineSearchService()
        let environment = SearchEnvironment(scene: "learn-tests", profile: "", budgetId: nil, token: "", access: .noBudget, language: "en",
                                            hideAmounts: false, viewMonth: "2026-12", today: "2026-12-17")
        let context = environment.context(handlers: SearchRoutes.handlerInfo)
        let opened = try service.open(context: context, sources: nil, expectedToken: nil)
        defer { try? service.close(session: opened.session) }
        let page = try service.query(context: context, request: SearchRequestWire(session: opened.session, request: 1, text: "split", scope: .learn))
        let hits = Array(page.best.map { [$0] } ?? []) + page.groups.flatMap(\.hits)
        XCTAssertFalse(hits.isEmpty, "Learn has something on splitting")
        XCTAssertEqual(Set(page.groups.map(\.kind)).subtracting([.learn]), [], "Learn alone")
        for hit in hits {
            if let destination = hit.destination { XCTAssertNotNil(SearchRoutes.handler(destination.key), destination.key) }
        }
    }

    func testLearnsStartingPointsAreRegistered() {
        for key in ["learn.startHere", "learn.home", "learn.checkin"] {
            XCTAssertNotNil(SearchRoutes.handler(key), key)
        }
    }
}
