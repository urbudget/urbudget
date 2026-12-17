import XCTest
@testable import UrBudget

/// Saved transaction views (SavedViews, F07): what's kept, where, and what opening one gives. Synthetic budgets only.
final class SavedViewsTests: XCTestCase {
    private var defaults: UserDefaults!
    private var suite = ""
    private let local = SavedViews.Scope(profile: "local", budget: "budget-a")

    override func setUp() {
        suite = "SavedViewsTests-\(UUID().uuidString)"
        defaults = UserDefaults(suiteName: suite)
    }
    override func tearDown() {
        defaults.removePersistentDomain(forName: suite)
    }

    private func budget() throws -> JSON {
        try JSON.parse(#"""
        {"accounts":[{"id":"checking","name":"Everyday","kind":"cash"},{"id":"card","name":"Credit card","kind":"credit"},{"id":"old","name":"Closed","kind":"cash","archived":true}],
         "categories":[{"id":"food","name":"Groceries"},{"id":"hidden","name":"Old hobby","hidden":true}],
         "subcategories":[{"id":"sc-coffee","categoryId":"food","name":"Coffee","archived":true}],
         "transactions":[
          {"id":"dec-market","date":"2026-12-05","accountId":"card","amount":-1000,"payee":"Market","status":"uncleared","splits":[{"amount":-1000,"categoryId":"food"}]},
          {"id":"dec-cafe","date":"2026-12-10","accountId":"card","amount":-500,"payee":"Cafe","status":"reconciled","splits":[{"amount":-500,"categoryId":"food"}]},
          {"id":"jan-market","date":"2027-01-05","accountId":"card","amount":-2000,"payee":"Market","status":"cleared","splits":[{"amount":-2000,"categoryId":"food"}]},
          {"id":"jan-payment","date":"2027-01-07","accountId":"checking","transferAccountId":"card","amount":-5000,"payee":"Payment","status":"cleared","transferStatus":"uncleared","splits":[]}]}
        """#)
    }
    private func filter(_ s: SavedViews.State) -> RegisterIndex.Filter {
        RegisterIndex.Filter(account: s.account, status: s.status, category: s.category, flag: s.flag, from: s.from, through: s.through,
                             minimum: s.minimum, maximum: s.maximum, search: s.search, order: s.order, subcategory: s.subcategory)
    }

    func testUnreconciledOnMyCardThisMonthSavedInDecemberOpensOnJanuaryWithTheCardsSideOfAPayment() throws {
        let index = RegisterIndex(budget: try budget())
        let (from, through) = SavedViews.range("thisMonth", today: "2026-12-15")
        let shown = SavedViews.State(account: "card", status: "notReconciled", preset: "thisMonth", from: from, through: through)
        XCTAssertEqual(index.matching(filter(shown)).map(\.id), ["dec-market"])
        let saved = SavedViews.save(defaults, local, name: " Unreconciled on my card this month ", shown)
        XCTAssertEqual(saved.name, "Unreconciled on my card this month")
        XCTAssertEqual(saved.dates, .init(preset: "thisMonth"))
        let stored = String(decoding: try XCTUnwrap(defaults.data(forKey: local.key)), as: UTF8.self)
        XCTAssertFalse(stored.contains("2026-12"))
        XCTAssertFalse(stored.contains("dec-market"))

        // The app started again in January: another reader of the same preferences.
        let restarted = try XCTUnwrap(UserDefaults(suiteName: suite))
        let view = try XCTUnwrap(SavedViews.load(restarted, local).first)
        let opened = SavedViews.state(of: view, today: "2027-01-15")
        XCTAssertEqual([opened.from, opened.through], ["2027-01-01", "2027-01-31"])
        let lines = index.matching(filter(opened))
        XCTAssertEqual(lines.map(\.id), ["jan-payment", "jan-market"])
        // The payment from checking, from the card's side: money in.
        XCTAssertEqual(lines.first?.amount(for: "card"), 5000)
        XCTAssertTrue(SavedViews.shows(view, opened))
    }

    func testAFixedDecemberRangeStaysFixedAndNoPresetIsGuessedFromDates() throws {
        let view = SavedViews.save(defaults, local, name: "December", .init(account: "card", preset: "custom", from: "2026-12-01", through: "2026-12-31"))
        XCTAssertEqual(view.dates, .init(preset: "custom", from: "2026-12-01", to: "2026-12-31"))
        let opened = SavedViews.state(of: try XCTUnwrap(SavedViews.load(defaults, local).first), today: "2027-06-01")
        XCTAssertEqual([opened.preset, opened.from, opened.through], ["custom", "2026-12-01", "2026-12-31"])
        let open = SavedViews.state(of: SavedViews.view(local, name: "From", .init(preset: "custom", from: "2026-12-01")), today: "2027-01-15")
        XCTAssertEqual([open.from, open.through], ["2026-12-01", ""])
    }

    func testPresetsAreTheDesktopsKeysAndRollingMonthsIncludeThisOne() {
        let june = "2027-06-10"
        XCTAssertEqual([SavedViews.range("last3", today: june).0, SavedViews.range("last3", today: june).1], ["2027-04-01", "2027-06-30"])
        XCTAssertEqual(SavedViews.range("last12", today: june).0, "2026-07-01")
        XCTAssertEqual([SavedViews.range("ytd", today: june).0, SavedViews.range("ytd", today: june).1], ["2027-01-01", "2027-06-30"])
        XCTAssertEqual([SavedViews.range("lastYear", today: june).0, SavedViews.range("lastYear", today: june).1], ["2026-01-01", "2026-12-31"])
        XCTAssertEqual(SavedViews.range("all", today: june).0, "")
        XCTAssertTrue(SavedViews.relative("last6"))
        XCTAssertFalse(SavedViews.relative("custom"))
        XCTAssertFalse(SavedViews.relative("all"))
    }

    func testKeepsTheOrderAndAmountsAndRenamingFollowsIds() throws {
        let state = SavedViews.State(search: "market", flag: "__any", category: "food", minimum: 2500, order: "amount")
        let view = SavedViews.save(defaults, local, name: "Big groceries", state)
        XCTAssertEqual(view.predicates.minimum, 2500)
        XCTAssertNil(view.predicates.maximum)
        let opened = SavedViews.state(of: try XCTUnwrap(SavedViews.load(defaults, local).first))
        XCTAssertEqual(opened, state)
        SavedViews.rename(defaults, local, id: view.id, to: "Large shops")
        XCTAssertEqual(SavedViews.load(defaults, local).map(\.id), [view.id])
        XCTAssertEqual(SavedViews.load(defaults, local).map(\.name), ["Large shops"])
        // The budget's names change; the ids the view keeps don't, so nothing needs repair.
        var renamed = try budget()
        try renamed.upsertRecord("categories", ["id": "food", "name": "Food at home"])
        try renamed.upsertRecord("accounts", ["id": "card", "name": "Travel card"])
        var onCard = state
        onCard.account = "card"
        XCTAssertEqual(SavedViews.problems(SavedViews.view(local, name: "Card food", onCard), in: renamed), [])
        // Sorted another way, it no longer shows the view; Update keeps the new order and the name.
        var payee = opened
        payee.order = "payee"
        XCTAssertFalse(SavedViews.shows(try XCTUnwrap(SavedViews.load(defaults, local).first), payee))
        SavedViews.update(defaults, local, id: view.id, payee)
        XCTAssertEqual(SavedViews.load(defaults, local).first?.order, "payee")
        XCTAssertEqual(SavedViews.load(defaults, local).first?.name, "Large shops")
    }

    func testAsksForRepairWhenAnAccountIsRemovedButNotForClosedOrHiddenOnes() throws {
        let view = SavedViews.save(defaults, local, name: "Card", .init(account: "card", status: "notReconciled"))
        XCTAssertEqual(SavedViews.problems(SavedViews.view(local, name: "Closed", .init(account: "old", category: "hidden")), in: try budget()), [])
        var withoutCard = try budget()
        withoutCard["accounts"] = .array(withoutCard.rows("accounts").filter { $0.text("id") != "card" })
        XCTAssertEqual(SavedViews.problems(view, in: withoutCard), [.account])
        let repaired = SavedViews.withoutProblems(view, in: withoutCard)
        XCTAssertEqual(repaired.account, "")
        XCTAssertEqual(repaired.predicates.status, "notReconciled")
        XCTAssertEqual(repaired.id, view.id)
        SavedViews.replace(defaults, local, with: repaired)
        XCTAssertEqual(SavedViews.problems(try XCTUnwrap(SavedViews.load(defaults, local).first), in: withoutCard), [])
    }

    func testFindsMissingCategoriesChildrenAndFiltersItCantRead() throws {
        let b = try budget()
        let base = SavedViews.view(local, name: "Base", .init(category: "food"))
        func with(_ change: (inout SavedViews.View) -> Void) -> SavedViews.View { var v = base; change(&v); return v }
        XCTAssertEqual(SavedViews.problems(with { $0.category = .init(id: "gone") }, in: b), [.category])
        XCTAssertEqual(SavedViews.problems(with { $0.category = .init(id: Unassigned) }, in: b), [])
        XCTAssertEqual(SavedViews.problems(with { $0.category = .init(id: NeedsCategory) }, in: b), [])
        XCTAssertEqual(SavedViews.problems(with { $0.category = .init(id: "food", subcategory: .init(mode: "id", id: "sc-gone")) }, in: b), [.subcategory])
        // An archived child is still there, and the register narrows to it, or to the plain lines, as saved.
        XCTAssertEqual(SavedViews.problems(with { $0.category = .init(id: "food", subcategory: .init(mode: "id", id: "sc-coffee")) }, in: b), [])
        XCTAssertEqual(SavedViews.problems(with { $0.category = .init(id: "food", subcategory: .init(mode: "none")) }, in: b), [])
        // Selectors it can't read, or one on the register's own choices, never widen.
        for odd in [SavedViews.View.Subcategory(mode: "all"), .init(mode: "id"), .init(mode: "id", id: " "), .init(mode: "none", id: "x")] {
            XCTAssertEqual(SavedViews.problems(with { $0.category = .init(id: "food", subcategory: odd) }, in: b), [.unreadable], "\(odd)")
        }
        XCTAssertEqual(SavedViews.problems(with { $0.category = .init(id: NeedsCategory, subcategory: .init(mode: "none")) }, in: b), [.unreadable])
        XCTAssertEqual(SavedViews.problems(with { $0.predicates.status = "pending" }, in: b), [.unreadable])
        XCTAssertEqual(SavedViews.problems(with { $0.order = "random" }, in: b), [.unreadable])
        // Schema 2 is this build's own (Request 57); a schema after it is one it can't read.
        XCTAssertEqual(SavedViews.problems(with { $0.schema = 3 }, in: b), [.unreadable])
    }

    func testAViewThisVersionCantReadIsListedAndKeptAsItWas() throws {
        let raw = #"{"version":1,"views":[{"id":"v-new","name":"From a newer app","schema":2,"dates":{"rule":"fiscalQuarter"}}]}"#
        defaults.set(Data(raw.utf8), forKey: local.key)
        let listed = SavedViews.load(defaults, local)
        XCTAssertEqual(listed.map(\.name), ["From a newer app"])
        XCTAssertEqual(SavedViews.problems(try XCTUnwrap(listed.first), in: try budget()), [.unreadable])
        SavedViews.save(defaults, local, name: "Mine", .init())
        let stored = String(decoding: try XCTUnwrap(defaults.data(forKey: local.key)), as: UTF8.self)
        XCTAssertTrue(stored.contains("fiscalQuarter"))
        XCTAssertEqual(SavedViews.load(defaults, local).map(\.name), ["From a newer app", "Mine"])
    }

    func testDeletesJustTheViewAndPutsItBack() {
        let first = SavedViews.save(defaults, local, name: "One", .init(search: "a"))
        SavedViews.save(defaults, local, name: "Two", .init(search: "b"))
        let other = SavedViews.Scope(profile: "local", budget: "budget-b")
        SavedViews.save(defaults, other, name: "Elsewhere", .init())
        let undo = SavedViews.delete(defaults, local, id: first.id)
        XCTAssertEqual(SavedViews.load(defaults, local).map(\.name), ["Two"])
        XCTAssertEqual(SavedViews.load(defaults, other).map(\.name), ["Elsewhere"])
        undo()
        XCTAssertEqual(SavedViews.load(defaults, local).map(\.name), ["One", "Two"])
    }

    func testEachBudgetAndProfileHasItsOwnAndACopyStartsWithNone() {
        SavedViews.save(defaults, local, name: "Card", .init(account: "card"))
        let signedIn = SavedViews.Scope(profile: SavedViews.profileKey("someone@example.test"), budget: "budget-a")
        for scope in [SavedViews.Scope(profile: "local", budget: "budget-b"), signedIn, SavedViews.Scope(profile: "local", budget: "budget-a-copy")] {
            XCTAssertTrue(SavedViews.load(defaults, scope).isEmpty)
        }
        XCTAssertEqual(SavedViews.load(defaults, local).count, 1)
        XCTAssertFalse(signedIn.key.contains("example"))
    }

    @MainActor func testTheModelForgetsTheOpenViewInAnotherBudget() {
        let view = SavedViews.save(defaults, local, name: "Card", .init(account: "card"))
        let model = SavedViewsModel(current: view.id, defaults: defaults)
        model.use(local)
        XCTAssertEqual(model.open?.id, view.id)
        model.use(SavedViews.Scope(profile: "local", budget: "budget-b"))
        XCTAssertNil(model.open)
        XCTAssertNil(model.current)
        XCTAssertTrue(model.views.isEmpty)
        model.use(nil)
        XCTAssertFalse(model.writable)
    }

    func testProfileKeysMatchTheOtherPlatformsAndHideTheEmail() throws {
        XCTAssertEqual(SavedViews.fnv1a64(""), "cbf29ce484222325")
        XCTAssertEqual(SavedViews.fnv1a64("a"), "af63dc4c8601ec8c")
        XCTAssertEqual(SavedViews.profileKey(" Someone@Example.TEST "), SavedViews.profileKey("someone@example.test"))
        XCTAssertEqual(SavedViews.profileKey(nil), "local")
        XCTAssertEqual(SavedViews.profile(of: try JSON.parse(#"{"email":null}"#)), "local")
        XCTAssertNil(SavedViews.profile(of: nil))
    }

    func testPermanentRemovalForgetsEveryProfilesViewsAndTrashKeepsThem() throws {
        let signedIn = SavedViews.Scope(profile: SavedViews.profileKey("someone@example.test"), budget: "budget-a")
        SavedViews.save(defaults, local, name: "A", .init())
        SavedViews.save(defaults, signedIn, name: "A signed in", .init())
        let b = SavedViews.Scope(profile: "local", budget: "budget-b")
        SavedViews.save(defaults, b, name: "B", .init())
        func entry(_ id: String, _ lifecycle: String) -> JSON {
            ["id": .string(id), "lifecycle": .string(lifecycle), "path": .string("/Library/v2/budgets/\(id)/budget.sqlite3")]
        }
        SavedViews.forgetPurged(defaults, entries: [entry("budget-a", "trashed"), entry("budget-b", "active")])
        XCTAssertEqual(SavedViews.load(defaults, local).count, 1)
        XCTAssertEqual(SavedViews.load(defaults, signedIn).count, 1)
        SavedViews.forgetPurged(defaults, entries: [entry("budget-a", "purged"), entry("budget-b", "active")])
        XCTAssertTrue(SavedViews.load(defaults, local).isEmpty)
        XCTAssertTrue(SavedViews.load(defaults, signedIn).isEmpty)
        XCTAssertEqual(SavedViews.load(defaults, b).count, 1)
        XCTAssertEqual(SavedViews.key(of: entry("budget-b", "active")), "budget-b")
        SavedViews.forget(defaults, budget: "budget-b")
        XCTAssertTrue(SavedViews.load(defaults, b).isEmpty)
    }

    func testAListFromANewerVersionIsLeftAlone() throws {
        defaults.set(Data(#"{"version":2,"views":[{"id":"v","name":"New"}]}"#.utf8), forKey: local.key)
        XCTAssertTrue(SavedViews.load(defaults, local).isEmpty)
        SavedViews.save(defaults, local, name: "Mine", .init())
        let stored = try XCTUnwrap(JSONSerialization.jsonObject(with: try XCTUnwrap(defaults.data(forKey: local.key))) as? [String: Any])
        XCTAssertEqual(stored["version"] as? Int, 2)
    }

    func testAChildSelectorOpensAsSavedAndOneThatNoLongerFitsIsRemovedWithItsCategory() throws {
        var b = try budget()
        b["subcategories"] = .array(b["subcategories"].array + [["id": "sc-market", "categoryId": "food", "name": "Market"]])
        var transactions = b["transactions"].array
        transactions[0]["splits"] = [["amount": -1000, "categoryId": "food", "subcategoryId": "sc-market"]]
        transactions[1]["splits"] = [["amount": -500, "categoryId": "food", "subcategoryId": "sc-coffee"]]
        b["transactions"] = .array(transactions)
        let index = RegisterIndex(budget: b)
        for (choice, ids) in [("sc-market", ["dec-market"]), ("sc-coffee", ["dec-cafe"]), (SubcategoryChoice.plainKey, ["jan-market"])] {
            let view = SavedViews.view(local, name: "Food", .init(category: "food", subcategory: choice))
            XCTAssertEqual(SavedViews.problems(view, in: b), [], choice)
            let state = SavedViews.state(of: view)
            XCTAssertEqual(state.subcategory, choice)
            XCTAssertEqual(index.matching(filter(state)).map(\.id), ids, choice)
            XCTAssertTrue(SavedViews.shows(view, state))
        }
        // The register's own choices keep no child.
        XCTAssertNil(SavedViews.view(local, name: "None", .init(category: NeedsCategory, subcategory: "sc-market")).category?.subcategory)
        // Market moved to another category: repair, and Remove takes the category with it rather than list all of Food.
        var moved = b
        moved["categories"] = .array(b["categories"].array + [["id": "dining", "name": "Dining"]])
        var definitions = b["subcategories"].array
        definitions[1]["categoryId"] = "dining"
        moved["subcategories"] = .array(definitions)
        let market = SavedViews.view(local, name: "Market", .init(category: "food", subcategory: "sc-market"))
        XCTAssertEqual(SavedViews.problems(market, in: moved), [.subcategory])
        let repaired = SavedViews.state(of: SavedViews.withoutProblems(market, in: moved))
        XCTAssertEqual(repaired.category, "")
        XCTAssertEqual(repaired.subcategory, "")
    }

    /// A7: a category and its child match on one line only, each by its own category.
    func testACategoryAndItsChildMatchOnOneLineOnly() throws {
        let b = try JSON.parse(#"""
        {"accounts":[{"id":"cash","name":"Cash","kind":"cash"},{"id":"savings","name":"Savings","kind":"cash"}],
         "categories":[{"id":"food","name":"Food"},{"id":"dining","name":"Dining"}],
         "subcategories":[{"id":"sc-groceries","categoryId":"food","name":"Groceries"},{"id":"sc-coffee","categoryId":"food","name":"Coffee"},
           {"id":"sc-dining-coffee","categoryId":"dining","name":"Coffee"}],
         "transactions":[
          {"id":"receipt","date":"2026-10-05","accountId":"cash","amount":-1500,"payee":"Market","status":"cleared","splits":[
            {"amount":-500,"categoryId":"food","subcategoryId":"sc-groceries"},{"amount":-500,"categoryId":"dining","subcategoryId":"sc-dining-coffee"},
            {"amount":-500,"categoryId":null,"transferAccountId":"savings"}]},
          {"id":"plain","date":"2026-10-06","accountId":"cash","amount":-1000,"payee":"Kiosk","status":"cleared","splits":[{"amount":-1000,"categoryId":"food"}]},
          {"id":"stale","date":"2026-10-07","accountId":"cash","amount":-700,"payee":"Bakery","status":"cleared","splits":[{"amount":-700,"categoryId":"food","subcategoryId":"sc-dining-coffee"}]}]}
        """#)
        let index = RegisterIndex(budget: b)
        func ids(_ category: String, _ child: String) -> [String] { index.matching(.init(category: category, subcategory: child)).map(\.id) }
        XCTAssertEqual(ids("food", "sc-groceries"), ["receipt"])
        XCTAssertEqual(ids("dining", "sc-dining-coffee"), ["receipt"])
        XCTAssertEqual(ids("food", "sc-dining-coffee"), [])
        XCTAssertEqual(ids("dining", "sc-groceries"), [])
        XCTAssertEqual(ids("food", "sc-coffee"), [])
        XCTAssertEqual(ids("food", SubcategoryChoice.plainKey), ["stale", "plain"])
        XCTAssertEqual(ids("", "sc-groceries"), [])
        XCTAssertEqual(index.matching(.init(search: "groceries")).map(\.id), ["receipt"])
    }
}
