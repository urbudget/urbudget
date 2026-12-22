import XCTest
@testable import UrBudget

/// Saved views schema 2 (Request 57, register contract section 4): the exact bytes written, and an
/// older or newer schema listed without repair and kept as found.
final class SavedViewsSchemaTests: XCTestCase {
    /// Date presets are the engine's (`date_presets`), asked of the runtime.
    override class func setUp() { TestLibrary.runtime() }

    private var defaults: UserDefaults!
    private var suite = ""
    private let scope = SavedViews.Scope(profile: "local", budget: "b1")

    override func setUp() {
        suite = "SavedViewsSchemaTests-\(UUID().uuidString)"
        defaults = UserDefaults(suiteName: suite)
    }
    override func tearDown() { defaults.removePersistentDomain(forName: suite) }

    private func stored() -> String { String(decoding: defaults.data(forKey: scope.key) ?? Data(), as: UTF8.self) }

    /// The contract's example, byte for byte.
    func testWritesTheContractsBytes() throws {
        let view = SavedViews.View(id: "v1", name: "Market runs", schema: 2, budget: "b1", account: "",
                                   query: RegisterQuery(text: "apples", terms: [.payee("Maple Market", exact: false)], dates: RegisterDates(preset: "lastMonth")),
                                   sort: .init(key: "date", desc: true))
        let expected = #"{"account":"","budget":"b1","id":"v1","name":"Market runs","order":{"desc":true,"key":"date"},"query":{"dates":{"preset":"lastMonth"},"terms":[{"field":"payee","value":"Maple Market"}],"text":"apples"},"schema":2}"#
        XCTAssertEqual(CanonicalJSON.string(SavedViews.json(of: view)), expected)
        // And it reads back as written, its payee term kept though the phone's fields don't edit it.
        let read = try XCTUnwrap(SavedViews.schema2(try JSON.parse(Data(expected.utf8))))
        XCTAssertEqual(CanonicalJSON.string(SavedViews.json(of: read)), expected)
    }

    /// A view saved here is schema 2: top-level account and query, no predicates, the phone's
    /// orders as {key, desc}, inclusive bounds by size.
    func testSavesSchema2() throws {
        let state = SavedViews.State(account: "card", search: "market", status: "notReconciled", flag: "__any", category: "food",
                                     preset: "custom", from: "2026-12-01", through: "2026-12-31", minimum: 2500, maximum: 9000, order: "oldest")
        SavedViews.save(defaults, scope, name: "Big", state)
        let list = try JSON.parse(Data(stored().utf8))
        XCTAssertEqual(list["version"].int, 1)
        let view = try XCTUnwrap(list["views"].array.first)
        XCTAssertEqual(view["schema"].int, 2)
        XCTAssertFalse(view.has("predicates"))
        XCTAssertEqual(view.text("account"), "card")
        XCTAssertEqual(view["order"].text("key"), "date")
        XCTAssertFalse(view["order"].bool)
        let terms = view["query"]["terms"].array.map(CanonicalJSON.string)
        XCTAssertEqual(terms, [#"{"field":"status","value":"unreconciled"}"#, #"{"field":"flag","value":"any"}"#,
                               #"{"field":"category","id":"food","value":""}"#,
                               #"{"field":"amount","op":">=","value":2500}"#, #"{"field":"amount","op":"<=","value":9000}"#])
        XCTAssertEqual(CanonicalJSON.string(view["query"]["dates"]), #"{"from":"2026-12-01","preset":"custom","to":"2026-12-31"}"#)
        XCTAssertEqual(SavedViews.state(of: try XCTUnwrap(SavedViews.load(defaults, scope).first)), state)
    }

    /// An older schema (schema 1, from test builds) is listed as one this build can't read, offers
    /// no repair, and is kept as found when another view is saved or it's renamed.
    func testAnOlderSchemaIsUnreadableAndKept() throws {
        let one = #"{"account":"card","budget":"b1","category":{"id":"food"},"dates":{"preset":"last3"},"id":"v-old","name":"Old","order":"amount","predicates":{"flag":"","maximum":7240,"minimum":7240,"search":"","status":"cleared"},"schema":1}"#
        defaults.set(Data(#"{"version":1,"views":["#.utf8) + Data(one.utf8) + Data("]}".utf8), forKey: scope.key)
        let old = try XCTUnwrap(SavedViews.load(defaults, scope).first)
        XCTAssertEqual(old.name, "Old")
        XCTAssertFalse(old.newer)
        XCTAssertNotEqual(old.schema, SavedViews.schema, "no repair")
        SavedViews.rename(defaults, scope, id: "v-old", to: "Renamed")
        SavedViews.save(defaults, scope, name: "New", .init())
        XCTAssertEqual(RawJSON.elements(of: "views", in: stored())?.first, one, "as found")
    }

    /// A schema a newer UrBudget wrote is listed, says so, offers no repair, and is kept.
    func testNewerSchemaIsListedWithoutRepair() throws {
        let three = #"{"id":"v-3","name":"Future","schema":3,"query":{"text":"x"},"order":{"key":"date","desc":true},"account":""}"#
        defaults.set(Data(#"{"version":1,"views":["#.utf8) + Data(three.utf8) + Data("]}".utf8), forKey: scope.key)
        let listed = try XCTUnwrap(SavedViews.load(defaults, scope).first)
        XCTAssertEqual(listed.name, "Future")
        XCTAssertTrue(listed.newer)
        SavedViews.save(defaults, scope, name: "Mine", .init())
        XCTAssertEqual(CanonicalJSON.string(try JSON.parse(Data(stored().utf8))["views"].array[0]),
                       CanonicalJSON.string(try JSON.parse(Data(three.utf8))))
    }

    /// Unknown fields at every level are written back on update; an order key phones don't sort by too.
    func testUpdateKeepsUnknownFields() throws {
        let two = #"{"account":"","budget":"b1","id":"v2","name":"Desk","order":{"desc":true,"key":"memo"},"query":{"terms":[],"text":"rent","x-q":1},"schema":2,"x-top":"kept"}"#
        defaults.set(Data(#"{"version":1,"views":["#.utf8) + Data(two.utf8) + Data("]}".utf8), forKey: scope.key)
        let view = try XCTUnwrap(SavedViews.load(defaults, scope).first)
        XCTAssertEqual(view.order, "newest", "a key phones don't sort by opens newest first")
        var state = SavedViews.state(of: view)
        state.search = "rent due"
        SavedViews.update(defaults, scope, id: "v2", state)
        let written = try JSON.parse(Data(stored().utf8))["views"].array[0]
        XCTAssertEqual(written.text("x-top"), "kept")
        XCTAssertEqual(written["query"]["x-q"].int, 1)
        XCTAssertEqual(written["order"].text("key"), "memo")
        XCTAssertEqual(written["query"].text("text"), "rent due")
    }
}

/// The shared fixture (`shared/fixtures/saved-views-v2.json`, made in Python by the matcher area):
/// every client writes the same bytes.
final class SavedViewsFixtureTests: XCTestCase {
    private var defaults: UserDefaults!
    private var suite = ""
    private let scope = SavedViews.Scope(profile: "local", budget: "b1")

    override func setUp() {
        suite = "SavedViewsFixtureTests-\(UUID().uuidString)"
        defaults = UserDefaults(suiteName: suite)
    }
    override func tearDown() { defaults.removePersistentDomain(forName: suite) }

    private func fixture() throws -> JSON {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "saved-views-v2", withExtension: "json"))
        return try JSON.parse(Data(contentsOf: url))
    }
    private func stored() -> String { String(decoding: defaults.data(forKey: scope.key) ?? Data(), as: UTF8.self) }

    /// `views`: written from `view` (keys unsorted) to `bytes` exactly; `bytes` read and written back give `bytes`.
    func testViewsWriteTheirBytes() throws {
        let cases = try fixture()["views"].array
        XCTAssertEqual(cases.count, 4)
        for item in cases {
            let name = item.text("name")
            let made = try XCTUnwrap(SavedViews.schema2(item["view"]), name)
            XCTAssertEqual(CanonicalJSON.string(SavedViews.json(of: made)), item.text("bytes"), name)
            let read = try XCTUnwrap(SavedViews.schema2(try JSON.parse(Data(item.text("bytes").utf8))), name)
            XCTAssertEqual(CanonicalJSON.string(SavedViews.json(of: read)), item.text("bytes"), name)
            // Through the list too: stored, read, and the list written again for another view.
            defaults.set(Data(("{\"version\":1,\"views\":[" + item.text("bytes") + "]}").utf8), forKey: scope.key)
            SavedViews.save(defaults, scope, name: "Other", .init())
            XCTAssertEqual(RawJSON.elements(of: "views", in: stored())?.first, item.text("bytes"), name)
        }
    }

    /// `older`: a schema 1 view is listed as one this build can't read, and written back as found.
    func testOlderIsKeptByteForByte() throws {
        let older = try fixture()["older"]
        defaults.set(Data(older.text("stored").utf8), forKey: scope.key)
        let listed = try XCTUnwrap(SavedViews.load(defaults, scope).first)
        XCTAssertEqual(listed.id, older.text("id"))
        SavedViews.rename(defaults, scope, id: listed.id, to: "Renamed here")
        SavedViews.save(defaults, scope, name: "Mine", .init())
        let original = try XCTUnwrap(RawJSON.elements(of: "views", in: older.text("stored"))?.first)
        XCTAssertEqual(RawJSON.elements(of: "views", in: stored())?.first, original)
    }

    /// `newer`: a schema 3 view is listed, says a newer UrBudget saved it, and is written back as found.
    func testNewerIsKeptByteForByte() throws {
        let newer = try fixture()["newer"]
        defaults.set(Data(newer.text("stored").utf8), forKey: scope.key)
        let listed = try XCTUnwrap(SavedViews.load(defaults, scope).first)
        XCTAssertEqual(listed.id, newer.text("id"))
        SavedViews.rename(defaults, scope, id: listed.id, to: "Renamed here")
        SavedViews.save(defaults, scope, name: "Mine", .init())
        let original = try XCTUnwrap(RawJSON.elements(of: "views", in: newer.text("stored"))?.first)
        XCTAssertEqual(RawJSON.elements(of: "views", in: stored())?.first, original)
    }
}
