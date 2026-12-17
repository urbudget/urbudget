import XCTest
@testable import UrBudget

/// This app's own attention groups and saved views for search (Request 57): `ClientAttentionState`
/// as attention.rs reads it, sent on open and again only when it changes, and a group's handle
/// checked before its destination opens.
@MainActor
final class SearchClientSourcesTests: XCTestCase {
    private let sample: JSON = {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .appendingPathComponent("../../docs/plans/2026-12-17-search-review/search-sample.json")
        return (try? JSON.parse(Data(contentsOf: url))) ?? [:]
    }()
    private let scope = SavedViews.Scope(profile: "local", budget: "b1")

    /// A view on a category the budget no longer has (repairable) and one a newer UrBudget saved (not).
    private func views() throws -> [SavedViews.View] {
        var gone = SavedViews.State()
        gone.category = "deleted-category"
        let broken = SavedViews.view(scope, name: "Old groceries", gone, id: "v-broken")
        let fine = SavedViews.view(scope, name: "Everything", SavedViews.State(), id: "v-fine")
        let suite = "SearchClientSourcesTests-\(UUID().uuidString)"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        SavedViews.add(defaults, scope, broken)
        SavedViews.add(defaults, scope, fine)
        // A schema 3 view, kept as found.
        var stored = try JSON.parse(defaults.data(forKey: scope.key) ?? Data())
        var list = stored["views"].array
        list.append(["id": "v-newer", "name": "From a later build", "schema": 3, "budget": "b1", "account": ""])
        stored["views"] = .array(list)
        defaults.set(Data(CanonicalJSON.string(stored).utf8), forKey: scope.key)
        return SavedViews.load(defaults, scope)
    }

    private func group(_ sources: SearchClientSources, _ kind: String) -> SearchClientAttentionGroup? {
        sources.attention?.groups.first { $0.kind == kind }
    }

    func testSavedViewsCountOnlyWhatThisBuildRepairs() throws {
        let sources = SearchClientSourcesReader.make(profile: "local", budgetId: "b1", sync: nil, views: try views(), budget: sample)
        let repair = try XCTUnwrap(group(sources, "savedViewRepair"))
        XCTAssertEqual(repair.availability, "complete")
        XCTAssertEqual(repair.count, 1, "the deleted category's view; a newer schema isn't a repair")
        XCTAssertEqual(repair.destination, "savedViews.repair")
        XCTAssertEqual(repair.handle, SearchClientSourcesReader.savedViewsHandle)
        XCTAssertEqual(sources.savedViews.map(\.id), ["v-broken", "v-fine", "v-newer"])
        XCTAssertEqual(sources.savedViews.map(\.broken), [true, false, true])
        XCTAssertNil(group(sources, "importReview"), "no import waits for review outside Bank connections")
        // Before the signed-in profile is known there are no views to read: unavailable, never a count of 0.
        let unknown = SearchClientSourcesReader.make(profile: nil, budgetId: "b1", sync: nil, views: [], budget: sample)
        XCTAssertEqual(group(unknown, "savedViewRepair")?.availability, "unavailable")
        XCTAssertNil(group(unknown, "savedViewRepair")?.count)
    }

    func testSyncReviewIsThisBudgetsAndNeverAnAllClearBeforeAReport() throws {
        let signedOut = SearchClientSourcesReader.make(profile: "local", budgetId: "b1", sync: ["email": ""], views: [], budget: sample)
        XCTAssertNil(group(signedOut, "syncReview"), "signed out, there's nothing to sync")
        let noReport = SearchClientSourcesReader.make(profile: "p1", budgetId: "b1", sync: ["email": "a@example.com", "sync": [:]], views: [], budget: sample)
        XCTAssertEqual(group(noReport, "syncReview")?.availability, "unavailable")
        XCTAssertNil(group(noReport, "syncReview")?.count)
        let report: JSON = ["email": "a@example.com", "sync": ["last": ["state": "ok", "budgets": [
            ["id": "b1", "state": "conflict"], ["id": "b2", "state": "conflict"], ["id": "b3", "state": "synced"]]]]]
        let waiting = SearchClientSourcesReader.make(profile: "p1", budgetId: "b1", sync: report, views: [], budget: sample)
        XCTAssertEqual(group(waiting, "syncReview")?.count, 1, "only the open budget's")
        XCTAssertEqual(group(waiting, "syncReview")?.availability, "complete")
        let other = SearchClientSourcesReader.make(profile: "p1", budgetId: "b3", sync: report, views: [], budget: sample)
        XCTAssertEqual(group(other, "syncReview")?.count, 0)
    }

    func testTheRevisionIsOfWhatWasSummarized() throws {
        let views = try views()
        let a = SearchClientSourcesReader.make(profile: "local", budgetId: "b1", sync: nil, views: views, budget: sample, asOf: Date(timeIntervalSince1970: 0))
        let b = SearchClientSourcesReader.make(profile: "local", budgetId: "b1", sync: nil, views: views, budget: sample, asOf: Date(timeIntervalSince1970: 600))
        XCTAssertEqual(a.attention?.sourceRevision, b.attention?.sourceRevision)
        XCTAssertNotEqual(a.attention?.asOf, b.attention?.asOf)
        XCTAssertEqual(a.attention?.asOf, "1970-01-01T00:00:00Z")
        let fewer = SearchClientSourcesReader.make(profile: "local", budgetId: "b1", sync: nil, views: Array(views.dropFirst()), budget: sample)
        XCTAssertNotEqual(a.attention?.sourceRevision, fewer.attention?.sourceRevision)
    }

    /// The engine's attention read (attention.rs, `client`) takes this summary as it is: it passes
    /// `validate()`, its groups come back with their counts, destinations and handles, and the
    /// revision is echoed.
    func testTheEnginesAttentionReadMergesThem() throws {
        let report: JSON = ["email": "a@example.com", "sync": ["last": ["state": "ok", "budgets": [["id": "b1", "state": "conflict"]]]]]
        let sources = SearchClientSourcesReader.make(profile: "p1", budgetId: "b1", sync: report, views: try views(), budget: sample)
        let attention = try XCTUnwrap(sources.attention)
        let reply = try NativeCore.engine("attention", budget: sample, params: [
            "asOfDate": "2026-12-17", "budgetId": "b1", "client": try JSON(encoding: attention)])
        XCTAssertEqual(reply.text("clientRevision"), attention.sourceRevision)
        XCTAssertFalse(reply["clientMismatch"].bool)
        let groups = reply.rows("groups")
        let repair = try XCTUnwrap(groups.first { $0.text("kind") == "savedViewRepair" })
        XCTAssertEqual(repair["count"].int, 1)
        XCTAssertEqual(repair.text("destination"), "savedViews.repair")
        XCTAssertEqual(repair.text("handle"), SearchClientSourcesReader.savedViewsHandle)
        let sync = try XCTUnwrap(groups.first { $0.text("kind") == "syncReview" })
        XCTAssertEqual(sync["count"].int, 1)
        XCTAssertEqual(sync.text("destination"), "sync.review")
        XCTAssertFalse(reply["allClear"].bool)
        // Another budget's summary is left out, and says so.
        let elsewhere = try NativeCore.engine("attention", budget: sample, params: [
            "asOfDate": "2026-12-17", "budgetId": "b2", "client": try JSON(encoding: attention)])
        XCTAssertTrue(elsewhere["clientMismatch"].bool)
        XCTAssertFalse(elsewhere.rows("groups").contains { $0.text("kind") == "savedViewRepair" })
    }

    /// Sent with the open, again only when they change, and the search asks again under the new key.
    func testSourcesGoWithTheOpenAndAgainOnlyWhenChanged() async throws {
        let service = SampleSearchService(budget: sample)
        let session = SearchSession(service: service, run: { $0() })
        var count = 1
        session.sources = {
            SearchClientSources(savedViews: [], attention: SearchClientAttention(
                profileId: "local", budgetId: "b1", sourceRevision: "", asOf: "",
                groups: [.init(kind: "savedViewRepair", availability: "complete", count: count, destination: "savedViews.repair", handle: "saved-views-repair")]))
        }
        let environment = SearchEnvironment(scene: "main", profile: "local", budgetId: "b1", token: "t1", access: .open, language: "en",
                                            hideAmounts: false, viewMonth: "2026-12", today: "2026-12-17")
        session.start(origin: SearchOrigin(tab: .budget, page: "budget"), environment: environment)
        for _ in 0..<20 { await Task.yield() }
        XCTAssertEqual(service.opens.last??.attention?.groups.first?.count, 1)
        XCTAssertFalse(session.sendSources(), "unchanged: nothing sent")
        XCTAssertTrue(service.sent.isEmpty)
        count = 0
        XCTAssertTrue(session.sendSources())
        for _ in 0..<20 { await Task.yield() }
        XCTAssertEqual(service.sent.last?.attention?.groups.first?.count, 0)
        XCTAssertFalse(session.opened?.contextKey.isEmpty ?? true, "the new key arrived")
    }

    /// A group's handle that no longer names anything opens nothing.
    func testAHandleIsCheckedBeforeOpening() {
        let some = SearchClientSources(savedViews: [], attention: SearchClientAttention(
            profileId: "local", budgetId: "b1", sourceRevision: "", asOf: "",
            groups: [.init(kind: "savedViewRepair", availability: "complete", count: 2, destination: "savedViews.repair", handle: "saved-views-repair"),
                     .init(kind: "syncReview", availability: "unavailable", count: nil, destination: "sync.review", handle: "sync-review")]))
        XCTAssertTrue(SearchClientSourcesReader.stillHas("saved-views-repair", in: some))
        XCTAssertFalse(SearchClientSourcesReader.stillHas("sync-review", in: some), "unavailable isn't members")
        XCTAssertFalse(SearchClientSourcesReader.stillHas("pending-sms", in: some))
        XCTAssertFalse(SearchClientSourcesReader.stillHas("saved-views-repair", in: nil))
    }

    func testRepairOpensTheFirstViewThatNeedsIt() throws {
        let suite = "SearchClientSourcesTests-\(UUID().uuidString)"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        addTeardownBlock { defaults.removePersistentDomain(forName: suite) }
        var gone = SavedViews.State()
        gone.category = "deleted-category"
        SavedViews.add(defaults, scope, SavedViews.view(scope, name: "Everything", SavedViews.State(), id: "v-fine"))
        SavedViews.add(defaults, scope, SavedViews.view(scope, name: "Old groceries", gone, id: "v-broken"))
        let model = SavedViewsModel(defaults: defaults)
        model.use(scope)
        XCTAssertTrue(model.askToRepair("", budget: sample))
        XCTAssertEqual(model.repairing?.view.id, "v-broken")
        XCTAssertEqual(model.repairing?.problems, [.category])
        model.repairing = nil
        XCTAssertFalse(model.askToRepair("v-fine", budget: sample), "nothing to repair in a view that opens")
        XCTAssertNil(model.repairing)

        var args = SearchDestinationArgs()
        XCTAssertEqual(SearchResultPage.register(.savedViewRepair, args: args, budget: sample).repair, "")
        args.savedViewId = "v-broken"
        XCTAssertEqual(SearchResultPage.register(.savedViewRepair, args: args, budget: sample).repair, "v-broken")
        XCTAssertNil(SearchResultPage.register(.savedView, args: args, budget: sample).repair)
    }
}
