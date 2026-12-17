import XCTest
@testable import UrBudget

/// Saved views schema 2 (Request 57, register contract section 4): the exact bytes written, schema
/// 1 read without rewriting, a newer schema listed without repair, and an earlier build (the base
/// commit's decoder and writer, copied below) keeping a schema 2 view as it was.
final class SavedViewsSchemaTests: XCTestCase {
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
        let view = SavedViews.View(id: "v1", name: "Market runs", schema: 2, budget: "b1", account: "", dates: .init(preset: "lastMonth"),
                                   category: nil, predicates: .init(search: "apples", status: "", flag: ""), order: "newest",
                                   query: RegisterQuery(text: "apples", terms: [.payee("Maple Market", exact: false)], dates: RegisterDates(preset: "lastMonth")),
                                   sort: .init(key: "date", desc: true))
        let expected = #"{"account":"","budget":"b1","id":"v1","name":"Market runs","order":{"desc":true,"key":"date"},"query":{"dates":{"preset":"lastMonth"},"terms":[{"field":"payee","value":"Maple Market"}],"text":"apples"},"schema":2}"#
        XCTAssertEqual(CanonicalJSON.string(SavedViews.json(of: view)), expected)
        // And it reads back as written, its payee term kept though the phone's fields don't edit it.
        let read = try XCTUnwrap(SavedViews.schema2(try JSON.parse(Data(expected.utf8))))
        XCTAssertEqual(CanonicalJSON.string(SavedViews.json(of: read)), expected)
        XCTAssertEqual(SavedViews.problems(read, in: [:]), [.unreadable], "a payee term the phone can't open as saved")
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

    /// Schema 1 is read as it is: converted in memory (inclusive bounds, preset, order) and never
    /// rewritten, even when another view is saved beside it.
    func testSchema1IsReadAndNeverRewritten() throws {
        let one = #"{"account":"card","budget":"b1","category":{"id":"food"},"dates":{"preset":"last3"},"id":"v-old","name":"Old","order":"amount","predicates":{"flag":"","maximum":7240,"minimum":7240,"search":"","status":"cleared"},"schema":1,"x-extra":{"kept":true}}"#
        defaults.set(Data(#"{"version":1,"views":["#.utf8) + Data(one.utf8) + Data("]}".utf8), forKey: scope.key)
        let old = try XCTUnwrap(SavedViews.load(defaults, scope).first)
        XCTAssertEqual(old.schema, 1)
        let state = SavedViews.state(of: old, today: "2026-12-17")
        XCTAssertEqual(state.minimum, 7240)
        XCTAssertEqual(state.maximum, 7240, "inclusive: 72.40 itself still matches")
        XCTAssertEqual(state.preset, "last3")
        XCTAssertEqual(state.order, "amount")
        // Its query, in memory, keeps the bounds inclusive.
        XCTAssertTrue(SavedViews.query(of: state).terms.contains(.amount(op: ">=", value: 7240, scope: nil)))
        SavedViews.save(defaults, scope, name: "New", .init())
        let list = try JSON.parse(Data(stored().utf8))
        XCTAssertEqual(CanonicalJSON.string(list["views"].array[0]), one, "schema 1 as found")
        XCTAssertEqual(list["views"].array[1]["schema"].int, 2)
        // Renaming is an edit: then it's written as schema 2, its bounds inclusive.
        SavedViews.rename(defaults, scope, id: "v-old", to: "Renamed")
        let renamed = try JSON.parse(Data(stored().utf8))["views"].array[0]
        XCTAssertEqual(renamed["schema"].int, 2)
        XCTAssertEqual(renamed["query"]["terms"].array.filter { $0.text("field") == "amount" }.map { $0.text("op") }, [">=", "<="])
    }

    /// A schema a newer UrBudget wrote is listed, says so, offers no repair, and is kept.
    func testNewerSchemaIsListedWithoutRepair() throws {
        let three = #"{"id":"v-3","name":"Future","schema":3,"query":{"text":"x"},"order":{"key":"date","desc":true},"account":""}"#
        defaults.set(Data(#"{"version":1,"views":["#.utf8) + Data(three.utf8) + Data("]}".utf8), forKey: scope.key)
        let listed = try XCTUnwrap(SavedViews.load(defaults, scope).first)
        XCTAssertEqual(listed.name, "Future")
        XCTAssertTrue(listed.newer)
        XCTAssertEqual(SavedViews.problems(listed, in: [:]), [.newer])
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

    /// Downgrade: the base build (`340d8249`) lists a schema 2 view as one it can't read and, when
    /// it writes the list (renaming another view), keeps it as it was; this build reads it again.
    func testAnEarlierBuildKeepsASchema2View() throws {
        let state = SavedViews.State(search: "apples", status: "cleared", preset: "lastMonth", minimum: 100, order: "payee")
        let saved = SavedViews.save(defaults, scope, name: "Two", state)
        let before = CanonicalJSON.string(try JSON.parse(Data(stored().utf8))["views"].array[0])
        // The earlier build: its decoder refuses schema 2, so the view is kept as unreadable.
        let legacy = LegacySavedViews.load(defaults, scope)
        XCTAssertEqual(legacy.map(\.schema), [-1])
        LegacySavedViews.write(defaults, scope, legacy + [LegacySavedViews.blank(id: "v-legacy", name: "From the old app", budget: "b1")])
        let after = try JSON.parse(Data(stored().utf8))["views"].array
        XCTAssertEqual(CanonicalJSON.string(after[0]), before, "the earlier build kept it as it was")
        // Back on this build, it opens as saved.
        let reread = SavedViews.load(defaults, scope)
        XCTAssertEqual(reread.map(\.id), [saved.id, "v-legacy"])
        XCTAssertEqual(SavedViews.state(of: reread[0]), SavedViews.state(of: saved))
    }
}

/// The base commit's (`340d8249`) saved-view decoder and writer, as an earlier build has them.
private enum LegacySavedViews {
    struct View: Codable {
        var id: String
        var name: String
        var schema: Int
        var budget: String
        var account: String
        var dates: Dates
        var category: Category?
        var predicates: Predicates
        var order: String
        struct Dates: Codable { var preset: String; var from: String?; var to: String? }
        struct Category: Codable { var id: String; var subcategory: Subcategory? }
        struct Subcategory: Codable { var mode: String; var id: String? }
        struct Predicates: Codable { var search: String; var status: String; var flag: String; var minimum: Int64?; var maximum: Int64? }
    }

    static func blank(id: String, name: String, budget: String) -> View {
        View(id: id, name: name, schema: 1, budget: budget, account: "", dates: .init(preset: "all"), category: nil,
             predicates: .init(search: "", status: "", flag: ""), order: "newest")
    }

    private static func raw(_ defaults: UserDefaults, _ scope: SavedViews.Scope) -> [String: Any]? {
        guard let data = defaults.data(forKey: scope.key) else { return nil }
        return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    }

    static func load(_ defaults: UserDefaults, _ scope: SavedViews.Scope) -> [View] {
        guard let stored = raw(defaults, scope), stored["version"] as? Int == 1, let views = stored["views"] as? [Any] else { return [] }
        return views.compactMap { item in
            guard let object = item as? [String: Any], let data = try? JSONSerialization.data(withJSONObject: object) else { return nil }
            if let view = try? JSONDecoder().decode(View.self, from: data) { return view }
            guard let id = object["id"] as? String, !id.isEmpty else { return nil }
            return View(id: id, name: object["name"] as? String ?? "", schema: -1, budget: scope.budget, account: "",
                        dates: .init(preset: "all"), category: nil, predicates: .init(search: "", status: "", flag: ""), order: "newest")
        }
    }

    static func write(_ defaults: UserDefaults, _ scope: SavedViews.Scope, _ views: [View]) {
        guard (raw(defaults, scope)?["version"] as? Int ?? 1) == 1 else { return }
        let encoder = JSONEncoder()
        encoder.outputFormatting = .sortedKeys
        var found: [String: Any] = [:]
        for case let object as [String: Any] in raw(defaults, scope)?["views"] as? [Any] ?? [] { if let id = object["id"] as? String { found[id] = object } }
        let list: [Any] = views.compactMap { view in
            if view.schema == -1 { return found[view.id] }
            return (try? encoder.encode(view)).flatMap { try? JSONSerialization.jsonObject(with: $0) }
        }
        if let data = try? JSONSerialization.data(withJSONObject: ["version": 1, "views": list], options: .sortedKeys) {
            defaults.set(data, forKey: scope.key)
        }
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

    /// `schema1`: an earlier list reads as queries (inclusive bounds, "all" as no dates), saving the
    /// contract's example leaves every schema 1 view's bytes as they were, and a rename writes schema 2.
    func testSchema1ReadsSavesAndRenames() throws {
        let fixture = try fixture()
        let one = fixture["schema1"]
        defaults.set(Data(one.text("stored").utf8), forKey: scope.key)
        let views = SavedViews.load(defaults, scope)
        let reads = one["reads"].array
        XCTAssertEqual(views.map(\.id), reads.map { $0.text("id") })
        for (view, expected) in zip(views, reads) {
            XCTAssertEqual(view.schema, 1, view.id)
            XCTAssertEqual(view.account, expected.text("account"), view.id)
            XCTAssertEqual(CanonicalJSON.string(try XCTUnwrap(view.query, view.id).json), CanonicalJSON.string(expected["query"]), view.id)
            XCTAssertEqual(view.sort?.key, expected["order"].text("key"), view.id)
            XCTAssertEqual(view.sort?.desc, expected["order"]["desc"].bool, view.id)
        }
        let example = try XCTUnwrap(SavedViews.schema2(fixture["views"].array[0]["view"]))
        SavedViews.add(defaults, scope, example)
        XCTAssertEqual(stored(), one.text("afterSave"))

        defaults.set(Data(one.text("stored").utf8), forKey: scope.key)
        SavedViews.rename(defaults, scope, id: "s2", to: "December spending")
        let elements = try XCTUnwrap(RawJSON.elements(of: "views", in: stored()))
        XCTAssertEqual(elements[1], one.text("renamed"))
        let before = try XCTUnwrap(RawJSON.elements(of: "views", in: one.text("stored")))
        XCTAssertEqual(elements[0], before[0], "the others' bytes as they were")
        XCTAssertEqual(elements[2], before[2])
    }

    /// `newer`: a schema 3 view is listed, says a newer UrBudget saved it, and is written back as found.
    func testNewerIsKeptByteForByte() throws {
        let newer = try fixture()["newer"]
        defaults.set(Data(newer.text("stored").utf8), forKey: scope.key)
        let listed = try XCTUnwrap(SavedViews.load(defaults, scope).first)
        XCTAssertEqual(listed.id, newer.text("id"))
        XCTAssertEqual(SavedViews.problems(listed, in: [:]), [.newer])
        SavedViews.rename(defaults, scope, id: listed.id, to: "Renamed here")
        SavedViews.save(defaults, scope, name: "Mine", .init())
        let original = try XCTUnwrap(RawJSON.elements(of: "views", in: newer.text("stored"))?.first)
        XCTAssertEqual(RawJSON.elements(of: "views", in: stored())?.first, original)
    }
}
