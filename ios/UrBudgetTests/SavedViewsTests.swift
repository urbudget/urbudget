import XCTest
@testable import UrBudget

/// Saved transaction views (SavedViews, F07): what's kept, where, and what opening one gives. Synthetic budgets only.
final class SavedViewsTests: XCTestCase {
    private var defaults: UserDefaults!
    private var suite = ""
    private let local = SavedViews.Scope(profile: "local", budget: "budget-a")

    /// A preset's days are the engine's (`date_presets`).
    override class func setUp() { TestLibrary.runtime() }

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
        let (from, through) = SavedViews.range("thisMonth", today: "2026-12-15")
        let shown = SavedViews.State(account: "card", status: "notReconciled", preset: "thisMonth", from: from, through: through)
        // What the register asks the matcher for: December's, not reconciled.
        let asked = try XCTUnwrap(RegisterMatchQuery.make(filter(shown)))
        XCTAssertEqual(asked.terms, [.status("unreconciled")])
        XCTAssertEqual(asked.dates, RegisterDates(preset: "custom", from: "2026-12-01", to: "2026-12-31"))
        let saved = SavedViews.save(defaults, local, name: " Unreconciled on my card this month ", shown)
        XCTAssertEqual(saved.name, "Unreconciled on my card this month")
        XCTAssertEqual(SavedViews.fields(of: saved)?.dates, .init(preset: "thisMonth"))
        let stored = String(decoding: try XCTUnwrap(defaults.data(forKey: local.key)), as: UTF8.self)
        XCTAssertFalse(stored.contains("2026-12"))
        XCTAssertFalse(stored.contains("dec-market"))

        // The app started again in January: another reader of the same preferences.
        let restarted = try XCTUnwrap(UserDefaults(suiteName: suite))
        let view = try XCTUnwrap(SavedViews.load(restarted, local).first)
        let opened = SavedViews.state(of: view, today: "2027-01-15")
        XCTAssertEqual([opened.from, opened.through], ["2027-01-01", "2027-01-31"])
        XCTAssertEqual(RegisterMatchQuery.make(filter(opened))?.dates, RegisterDates(preset: "custom", from: "2027-01-01", to: "2027-01-31"))
        // The payment from checking, from the card's side: money in.
        XCTAssertEqual(RegisterIndex(budget: try budget()).entries.first { $0.id == "jan-payment" }?.amount(for: "card"), 5000)
        XCTAssertTrue(SavedViews.shows(view, opened))
    }

    func testAFixedDecemberRangeStaysFixedAndNoPresetIsGuessedFromDates() throws {
        let view = SavedViews.save(defaults, local, name: "December", .init(account: "card", preset: "custom", from: "2026-12-01", through: "2026-12-31"))
        XCTAssertEqual(SavedViews.fields(of: view)?.dates, .init(preset: "custom", from: "2026-12-01", to: "2026-12-31"))
        let opened = SavedViews.state(of: try XCTUnwrap(SavedViews.load(defaults, local).first), today: "2027-06-01")
        XCTAssertEqual([opened.preset, opened.from, opened.through], ["custom", "2026-12-01", "2026-12-31"])
        let open = SavedViews.state(of: SavedViews.view(local, name: "From", .init(preset: "custom", from: "2026-12-01")), today: "2027-01-15")
        XCTAssertEqual([open.from, open.through], ["2026-12-01", ""])
    }

    /// The presets' days are the engine's (search/query.rs `presets_work_out_against_the_day`);
    /// all dates has none.
    func testPresetsAreTheDesktopsKeysAndRollingMonthsIncludeThisOne() {
        let june = "2027-06-10"
        XCTAssertEqual([SavedViews.range("last3", today: june).0, SavedViews.range("last3", today: june).1], ["2027-04-01", "2027-06-30"])
        XCTAssertEqual(SavedViews.range("all", today: june).0, "")
        XCTAssertTrue(SavedViews.relative("last6"))
        XCTAssertFalse(SavedViews.relative("custom"))
        XCTAssertFalse(SavedViews.relative("all"))
    }

    func testKeepsTheOrderAndAmountsAndRenamingFollowsIds() throws {
        let state = SavedViews.State(search: "market", flag: "__any", category: "food", minimum: 2500, order: "amount")
        let view = SavedViews.save(defaults, local, name: "Big groceries", state)
        XCTAssertEqual(SavedViews.fields(of: view)?.predicates.minimum, 2500)
        XCTAssertNil(SavedViews.fields(of: view)?.predicates.maximum)
        let opened = SavedViews.state(of: try XCTUnwrap(SavedViews.load(defaults, local).first))
        XCTAssertEqual(opened, state)
        SavedViews.rename(defaults, local, id: view.id, to: "Large shops")
        XCTAssertEqual(SavedViews.load(defaults, local).map(\.id), [view.id])
        XCTAssertEqual(SavedViews.load(defaults, local).map(\.name), ["Large shops"])
        // Sorted another way, it no longer shows the view; Update keeps the new order and the name.
        var payee = opened
        payee.order = "payee"
        XCTAssertFalse(SavedViews.shows(try XCTUnwrap(SavedViews.load(defaults, local).first), payee))
        SavedViews.update(defaults, local, id: view.id, payee)
        XCTAssertEqual(SavedViews.load(defaults, local).first?.order, "payee")
        XCTAssertEqual(SavedViews.load(defaults, local).first?.name, "Large shops")
    }

    /// Repair of a view whose account was removed (the engine's problem, search/views.rs): opened
    /// anyway, it lists every account, with the rest of its filters.
    func testARepairedViewDropsTheAccountThatWasRemoved() throws {
        let view = SavedViews.save(defaults, local, name: "Card", .init(account: "card", status: "notReconciled"))
        var withoutCard = try budget()
        withoutCard["accounts"] = .array(withoutCard.rows("accounts").filter { $0.text("id") != "card" })
        let repaired = SavedViews.withoutProblems(view, [.account], in: withoutCard)
        XCTAssertEqual(repaired.account, "")
        XCTAssertEqual(SavedViews.fields(of: repaired)?.predicates.status, "notReconciled")
        XCTAssertEqual(repaired.id, view.id)
        SavedViews.replace(defaults, local, with: repaired)
        XCTAssertEqual(SavedViews.load(defaults, local).first?.account, "")
    }

    func testAViewThisVersionCantReadIsListedAndKeptAsItWas() throws {
        let raw = #"{"version":1,"views":[{"id":"v-new","name":"From a newer app","schema":2,"dates":{"rule":"fiscalQuarter"}}]}"#
        defaults.set(Data(raw.utf8), forKey: local.key)
        let listed = SavedViews.load(defaults, local)
        XCTAssertEqual(listed.map(\.name), ["From a newer app"])
        XCTAssertEqual(listed.first?.schema, -1, "one this version can't read")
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
        let choices: [(String, RegisterTerm.Subcategory)] = [("sc-market", .child("sc-market")), ("sc-coffee", .child("sc-coffee")),
                                                             (SubcategoryChoice.plainKey, RegisterTerm.Subcategory.none)]
        for (choice, child) in choices {
            let view = SavedViews.view(local, name: "Food", .init(category: "food", subcategory: choice))
            let state = SavedViews.state(of: view)
            XCTAssertEqual(state.subcategory, choice)
            // The register asks the matcher for that child's lines of Food (or its plain ones).
            XCTAssertEqual(RegisterMatchQuery.make(filter(state))?.terms, [.category(value: "", id: "food", subcategory: child, detail: nil)], choice)
            XCTAssertTrue(SavedViews.shows(view, state))
        }
        // The register's own choices keep no child.
        XCTAssertNil(SavedViews.fields(of: SavedViews.view(local, name: "None", .init(category: NeedsCategory, subcategory: "sc-market")))?.category?.subcategory)
        // Market moved to another category: repair, and Remove takes the category with it rather than list all of Food.
        var moved = b
        moved["categories"] = .array(b["categories"].array + [["id": "dining", "name": "Dining"]])
        var definitions = b["subcategories"].array
        definitions[1]["categoryId"] = "dining"
        moved["subcategories"] = .array(definitions)
        let market = SavedViews.view(local, name: "Market", .init(category: "food", subcategory: "sc-market"))
        let repaired = SavedViews.state(of: SavedViews.withoutProblems(market, [.subcategory], in: moved))
        XCTAssertEqual(repaired.category, "")
        XCTAssertEqual(repaired.subcategory, "")
    }

    /// The register's filter line writes a custom range in the budget's date format, as reports
    /// write it, never "1 Dec 2026" beside a report's "12/01/2026" (phone screenshot fixes, item 1).
    func testTheFilterLinesDatesUseTheBudgetsDateFormat() {
        Money.configure(budget: ["currency": "USD", "dateFormat": "mdy"])
        defer { Money.configure(budget: ["currency": "SAR"]) }
        XCTAssertEqual(dateRangeLabel("2026-12-01", "2026-12-31"), "12/01/2026 – 12/31/2026")
        XCTAssertEqual(dateRangeLabel("2026-12-01", ""), String(localized: "From \("12/01/2026")"))
        XCTAssertEqual(dateRangeLabel("", "2026-12-31"), String(localized: "Through \("12/31/2026")"))
        XCTAssertEqual(dateRangeLabel("", ""), String(localized: "Any date"))
        Money.configure(budget: ["currency": "EUR", "dateFormat": "dmy"])
        XCTAssertEqual(dateRangeLabel("2026-12-01", "2026-12-31"), "01/12/2026 – 31/12/2026")
    }

    /// The Filters sheet's dates on Done (`RegisterFilterDates`): "Custom range" switched off clears
    /// a preset's days too; on, the days come in order and a preset stays only while its days do.
    /// Nil: the register's dates are left as they are.
    func testTheFiltersSheetsDatesOnDone() {
        let today = "2026-12-20"
        let december = SavedViews.range("thisMonth", today: today)
        func done(_ custom: Bool, _ from: String, _ through: String, _ preset: String, opened: (String, String)) -> [String]? {
            RegisterFilterDates.done(custom: custom, from: from, through: through, preset: preset, opened: opened, today: today)
                .map { [$0.preset, $0.from, $0.through] }
        }
        // Opened on "This month" (the switch on), switched off: no dates and no preset, so the
        // month's days don't stay in force or come back at midnight.
        XCTAssertEqual(done(false, december.0, december.1, "thisMonth", opened: december), ["all", "", ""])
        XCTAssertEqual(done(false, "2026-11-03", "2026-11-30", "custom", opened: ("2026-11-01", "2026-11-30")), ["all", "", ""])
        XCTAssertNil(done(false, "", "", "all", opened: ("", "")))
        // Left as they opened: nothing changes, and the preset keeps moving on with the date.
        XCTAssertNil(done(true, december.0, december.1, "thisMonth", opened: december))
        XCTAssertNil(done(true, "2026-11-01", "2026-11-30", "custom", opened: ("2026-11-01", "2026-11-30")))
        // A day changed: custom, which midnight leaves alone.
        XCTAssertEqual(done(true, "2026-12-05", december.1, "thisMonth", opened: december), ["custom", "2026-12-05", "2026-12-31"])
        // From after Through: put in order.
        XCTAssertEqual(done(true, "2026-12-31", "2026-12-01", "all", opened: ("", "")), ["custom", "2026-12-01", "2026-12-31"])
        XCTAssertEqual(done(true, "2026-12-31", "2026-12-02", "thisMonth", opened: december), ["custom", "2026-12-02", "2026-12-31"])
        // The month's own days, picked the wrong way round, are still the month's.
        XCTAssertNil(done(true, "2026-12-31", "2026-12-01", "thisMonth", opened: december))
        // Days not picked are the ones the sheet showed: the last 30 days, in order.
        XCTAssertEqual(done(true, "", "", "all", opened: ("", "")), ["custom", "2026-11-20", today])
        XCTAssertEqual(done(true, "2026-12-25", "", "all", opened: ("", "")), ["custom", today, "2026-12-25"])
    }
}
