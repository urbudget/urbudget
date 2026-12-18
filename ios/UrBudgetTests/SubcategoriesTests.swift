import XCTest
@testable import UrBudget

/// The examples the engine, desktop and Android read too (shared/fixtures/subcategories*.json, Request 35).
final class SubcategoriesTests: XCTestCase {
    private func fixture(_ name: String) throws -> JSON {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: name, withExtension: "json"))
        return try JSON.parse(Data(contentsOf: url))
    }

    private func described(_ resolution: SubcategoryResolution) -> String {
        switch resolution {
        case .plain: return "plain"
        case .valid(let s): return "valid \(s.id)"
        case .unavailable(let reason): return "unavailable \(reason.rawValue)"
        }
    }

    func testNamesCompareAsTheEngineDoes() throws {
        let names = try fixture("subcategories")["names"].array.map(\.string)
        let keys = try fixture("subcategories-expected")["nameKeys"].array.map(\.string)
        XCTAssertEqual(names.count, keys.count)
        XCTAssertEqual(names.map(subcategoryNameKey), keys)
    }

    func testStoredChoicesReadAsTheFixtureExpects() throws {
        let budget = try fixture("subcategories")["lines"]["budget"]
        let expected = try fixture("subcategories-expected")["lines"]
        let index = SubcategoryIndex(budget: budget)
        for want in expected.rows("resolutions") {
            let t = try XCTUnwrap(budget.row("transactions", id: want.text("transaction")))
            let line = t["splits"].array[Int(want.long("line"))]
            let label = want.text("transaction")
            XCTAssertEqual(index.eligible(transaction: t, line: line), want.flag("eligible"), label)
            let got = index.resolve(transaction: t, line: line)
            switch want.text("resolution") {
            case "valid":
                XCTAssertEqual(described(got), "valid \(want.text("subcategoryId"))", label)
                if case .valid(let s) = got {
                    XCTAssertEqual(s.archived, want.flag("archived"), label)
                    XCTAssertEqual(index.path(s), want["path"].array.map(\.string), label)
                }
            case "unavailable": XCTAssertEqual(described(got), "unavailable \(want.text("reason"))", label)
            default: XCTAssertEqual(described(got), "plain", label)
            }
        }
        for want in expected.rows("categories") {
            let category = want.text("categoryId")
            XCTAssertEqual(index.canHaveChildren(category), want.flag("canHaveChildren"), category)
            let children = index.children(category)
            XCTAssertEqual(children.map(\.id), want.rows("children").map { $0.text("id") }, category)
            for (s, w) in zip(children, want.rows("children")) {
                XCTAssertEqual(s.name, w.text("name"))
                XCTAssertEqual(s.archived, w.flag("archived"))
                XCTAssertEqual(index.ordinal(s), Int(w.long("ordinal")), s.id)
                XCTAssertEqual(index.path(s), w["path"].array.map(\.string))
            }
        }
        for want in expected.rows("defaults") {
            let record = try XCTUnwrap(budget.row(want.text("list"), id: want.text("id")))
            let wanted = want.text("resolution") == "valid" ? "valid \(want.text("subcategoryId"))" : "unavailable \(want.text("reason"))"
            XCTAssertEqual(described(index.resolveDefault(record)), wanted, want.text("id"))
        }
        XCTAssertEqual(index.named("dining", " SNACKS")?.id, "sc-snacks-a")
    }

    func testABudgetWithoutAnyReadsAsBefore() throws {
        var budget = try fixture("subcategories")["lines"]["budget"]
        budget.remove("subcategories")
        let index = SubcategoryIndex(budget: budget)
        XCTAssertTrue(index.list.isEmpty)
        XCTAssertEqual(index.resolve(transaction: ["accountId": "cash"], line: ["categoryId": "food", "amount": -100]), .plain)
    }

    func testChoicesAndUnknownFieldsTravelThroughPatches() throws {
        let before = try fixture("subcategories")["lines"]["budget"]
        var after = before
        var list = before["subcategories"].array
        list.append(["id": "sc-new", "categoryId": "food", "name": "New"])
        after["subcategories"] = .array(list)
        var rows = before["transactions"].array
        var splits = rows[2]["splits"].array
        splits[0]["subcategoryId"] = "sc-groceries"
        rows[2]["splits"] = .array(splits)
        after["transactions"] = .array(rows)
        let patch = BudgetPatch.diff(from: before, to: after)
        let applied = BudgetPatch.apply(patch, to: before)
        XCTAssertTrue(BudgetPatch.same(applied, after))
        let index = SubcategoryIndex(budget: applied)
        XCTAssertEqual(index.get("sc-new")?.name, "New")
        let t = applied["transactions"].array[2]
        XCTAssertEqual(index.resolve(transaction: t, line: t["splits"].array[0]), .valid(try XCTUnwrap(index.get("sc-groceries"))))
        XCTAssertTrue(applied.serialized().contains("futureDefinitionField"))
        XCTAssertTrue(applied.serialized().contains("futureLineField"))
    }

    /// A4 in a report's drill: Food's lines show their paths and a row narrows them, with the engine's rows as they come.
    func testA4FoodsDrillShowsPathsAndARowNarrowsIt() throws {
        let file = try fixture("subcategories")
        var budget = file["budget"]
        budget["transactions"] = file["cases"]["A4"]["transactions"]
        let ctx = ReportMath.parseBudget(budget, today: "2026-10-21")
        func line(_ id: String, _ at: Int, _ account: String, _ payee: String, _ amount: Int64, _ child: String?) -> JSON {
            var item: JSON = ["transactionId": .string(id), "date": .string("2026-10-0\(at + 1)"), "accountId": .string(account), "categoryId": "food",
                              "payee": .string(payee), "memo": "", "amount": JSON(amount), "lineKey": .string("\(id):\(at)")]
            if let child { item["subcategoryId"] = .string(child) }
            return item
        }
        let items = [line("a4-receipt", 0, "card", "Market", 4500, "sc-groceries"), line("a4-receipt", 1, "card", "Market", 500, "sc-coffee"),
                     line("a4-cash", 0, "cash", "Kiosk", 1000, nil), line("a4-refund", 0, "card", "Market", -500, "sc-groceries")]
        let all = ReportMath.drillFromDetails(items, budget, ctx, from: "2026-10-01", to: "2026-10-31", accounts: [])
        XCTAssertEqual(all.count, "3")
        XCTAssertTrue(all.lines.contains { $0.detail.hasSuffix(subcategoryPath("Food & Drinks", "Coffee")) })
        XCTAssertEqual(all.lines.map(\.subcategoryId).filter { $0 == nil }.count, 1)
        let currency = budget.text("currency")
        for (choice, total, count) in [(SubcategoryChoice.child("sc-coffee"), Int64(500), "1"), (.child("sc-groceries"), 4000, "2"), (.plain, 1000, "1"), (.all, 5500, "3")] {
            let narrowed = ReportMath.narrowed(all, to: choice, currency: currency)
            XCTAssertEqual(narrowed.figure, Money.format(total, currency: currency), "\(choice)")
            XCTAssertEqual(narrowed.count, count, "\(choice)")
        }
        // The rows as the engine answers them: plain last, archived marked, a shared name numbered.
        let answer = try JSON.parse(#"""
        {"rows":[{"subcategoryId":"sc-groceries","name":"Groceries","amount":4000,"transactionCount":2,"lineCount":2},
          {"subcategoryId":"sc-old","name":"Old label","archived":true,"amount":0,"transactionCount":1,"lineCount":2},
          {"subcategoryId":"sc-coffee","name":"Coffee","ordinal":2,"amount":-500,"transactionCount":1,"lineCount":1},
          {"subcategoryId":null,"amount":1000,"transactionCount":1,"lineCount":1}]}
        """#)
        let rows = ReportMath.subcategoryRows(answer, ctx)
        XCTAssertEqual(rows.map(\.subcategoryId), ["sc-groceries", "sc-old", "sc-coffee", nil])
        XCTAssertEqual(rows.map(\.name), ["Groceries", "Old label", "Coffee (2)", String(localized: "No subcategory")])
        XCTAssertEqual(rows.map(\.archived), [false, true, false, false])
        XCTAssertEqual(rows.map(\.negative), [false, false, true, false])
        XCTAssertEqual(rows.map(\.choice), [.child("sc-groceries"), .child("sc-old"), .child("sc-coffee"), .plain])
        // The request is the report's own scope; a choice adds its selector.
        let request = ReportMath.subcategoryRequest(from: "2026-10", to: "2026-10", accounts: ["card"], categories: [], parent: "food", choice: .child("sc-coffee"))
        XCTAssertEqual(request["parentCategoryId"].string, "food")
        XCTAssertEqual(request["accountIds"].array.map(\.string), ["card"])
        XCTAssertEqual(request["subcategory"], ["mode": "id", "id": "sc-coffee"])
        XCTAssertEqual(ReportMath.subcategoryRequest(from: "2026-10", to: "2026-10", accounts: [], categories: [], parent: "food", choice: .plain)["subcategory"], ["mode": "none"])
        XCTAssertTrue(ReportMath.subcategoryRequest(from: "2026-10", to: "2026-10", accounts: [], categories: [], parent: "food")["subcategory"].isNull)
        // A child gone or another category's falls back to the whole category.
        let index = SubcategoryIndex(budget: budget)
        XCTAssertEqual(SubcategoryChoice.child("sc-coffee").current(in: index, parent: "food"), .child("sc-coffee"))
        XCTAssertEqual(SubcategoryChoice.child("sc-lunch").current(in: index, parent: "food"), .all)
        XCTAssertEqual(SubcategoryChoice.child("sc-gone").current(in: index, parent: "food"), .all)
        XCTAssertEqual(SubcategoryChoice.plain.current(in: index, parent: "food"), .plain)
        XCTAssertTrue(SubcategoryChoice.has(index, parent: "food"))
        XCTAssertFalse(SubcategoryChoice.has(index, parent: "card-payment"))
        XCTAssertEqual(SubcategoryChoice(key: SubcategoryChoice.plainKey), .plain)
        XCTAssertEqual(SubcategoryChoice(key: ""), .all)
    }

    // MARK: Brief 03b: money back, replacement and payee rules through the engine, as the sheets call it

    /// The fixture's budget with the A4 receipt and a deposit with `free` lines: the first $60, the others $1.
    private func crowded(_ free: Int) throws -> JSON {
        let f = try fixture("subcategories")
        var budget = f["budget"]
        var splits: [JSON] = [["categoryId": .null, "amount": 6_000]]
        splits += Array(repeating: ["categoryId": .null, "amount": 100], count: free - 1)
        let deposit: JSON = ["id": "deposit", "date": "2026-10-09", "accountId": "cash", "payee": "Pay", "memo": "", "amount": .int(Int64(6_000 + (free - 1) * 100)),
                             "status": "cleared", "splits": .array(splits), "transferAccountId": .null, "transferStatus": .null]
        budget["transactions"] = [f["cases"]["A4"]["transactions"][0], deposit]
        return budget
    }

    /// A23 and A30 on the phone's path: a deposit that fits only with less detail is refused with
    /// CONFIRM_REDUCED_DETAIL and nothing written; the sheet's read shows the shares; the key
    /// confirms; a key the budget moved past is STALE_PREVIEW; 98 lines keep the detail.
    func testMoneyBackNearTheLineLimitAsksBeforeReducingDetail() throws {
        let request: JSON = ["expenseId": "a4-receipt", "amount": 5_000, "existingId": "deposit"]
        let full = try NativeCore.engine("reimburse", budget: try crowded(98), params: request)
        XCTAssertEqual(full.row("transactions", id: "deposit")?.rows("splits").count, 100)
        XCTAssertEqual(full.row("transactions", id: "deposit")?.rows("splits").suffix(2).map { $0.text("subcategoryId") }, ["sc-groceries", "sc-coffee"])

        let budget = try crowded(99)
        XCTAssertThrowsError(try NativeCore.engine("reimburse", budget: budget, params: request)) { error in
            XCTAssertTrue(error.localizedDescription.hasPrefix(EngineCodes.reduced), error.localizedDescription)
            XCTAssertFalse(BudgetStore.readable(error).contains("CONFIRM_REDUCED_DETAIL"))
        }
        let shown = try NativeCore.engine("reimbursementPreview", budget: budget, params: request)
        XCTAssertEqual([shown.long("lineCount"), shown.long("fullLineCount")], [100, 101])
        XCTAssertTrue(shown.flag("reducedDetail"))
        XCTAssertEqual(shown.rows("allocations").map { [$0.text("categoryId"), $0.text("subcategoryId")] }, [["food", ""]])
        var confirmed = request
        confirmed["confirmedPreviewKey"] = .string(shown.text("previewKey"))

        var moved = budget
        var deposit = try XCTUnwrap(moved.row("transactions", id: "deposit"))
        var splits = deposit.rows("splits")
        let last = splits.removeLast()
        splits[0]["amount"] = .int(splits[0].long("amount") + last.long("amount"))
        deposit["splits"] = .array(splits)
        try moved.upsertRecord("transactions", deposit)
        XCTAssertThrowsError(try NativeCore.engine("reimburse", budget: moved, params: confirmed)) { error in
            XCTAssertTrue(error.localizedDescription.hasPrefix(EngineCodes.stale), error.localizedDescription)
        }

        let saved = try NativeCore.engine("reimburse", budget: budget, params: confirmed)
        let lines = try XCTUnwrap(saved.row("transactions", id: "deposit")).rows("splits")
        XCTAssertEqual(lines.count, 100)
        XCTAssertEqual(lines.last.map { [$0.text("categoryId"), $0.text("subcategoryId"), String($0.long("amount"))] }, ["food", "", "5000"])
    }

    /// A27 and A28 on the phone's path: the replacement preview offers keeping Dining Out as a
    /// subcategory, its key confirms the delete, and a key the budget moved past is STALE_PREVIEW.
    func testReplacingACategoryCanKeepItAsASubcategory() throws {
        let f = try fixture("subcategories")
        var budget = f["budget"]
        // A category with subcategories of its own can't become one (A28): Dining Out without its Lunch.
        budget["subcategories"] = .array(budget.rows("subcategories").filter { $0.text("categoryId") != "dining" })
        budget["transactions"] = [["id": "lunch", "date": "2026-10-07", "accountId": "card", "payee": "Cafe", "memo": "", "amount": -2_000, "status": "cleared",
                                   "splits": [["categoryId": "dining", "amount": -2_000]], "transferAccountId": .null, "transferStatus": .null]]
        let refused = try NativeCore.engine("categoryReplacementPreview", budget: f["budget"], params: ["id": "dining", "replacement": "food"])
        XCTAssertFalse(refused.flag("keepOffered"))
        XCTAssertEqual(refused.text("keepRefusal"), "A category with subcategories of its own can't become one.")
        let request: JSON = ["id": "dining", "replacement": "food", "keepAsSubcategory": ["mode": "create", "id": "sc-dining", "name": "Dining Out"]]
        let shown = try NativeCore.engine("categoryReplacementPreview", budget: budget, params: request)
        XCTAssertTrue(shown.flag("used"))
        XCTAssertTrue(shown.flag("keepOffered"))
        XCTAssertEqual(shown["counts"].long("labeled"), 1)
        XCTAssertTrue(shown.flag("sameAsPlain"), "Keeping a subcategory never changes money")
        var action = request
        action["type"] = "deleteCategory"
        action["confirmedPreviewKey"] = .string(shown.text("previewKey"))

        var moved = budget
        try moved.upsertRecord("transactions", ["id": "more", "date": "2026-10-08", "accountId": "card", "payee": "Cafe", "memo": "", "amount": -500, "status": "cleared",
                                                "splits": [["categoryId": "dining", "amount": -500]], "transferAccountId": .null, "transferStatus": .null])
        XCTAssertThrowsError(try NativeCore.engine("workflow", budget: moved, params: ["action": action])) { error in
            XCTAssertTrue(error.localizedDescription.hasPrefix(EngineCodes.stale), error.localizedDescription)
        }

        let after = try NativeCore.engine("workflow", budget: budget, params: ["action": action])
        XCTAssertNil(after.row("categories", id: "dining"))
        let line = try XCTUnwrap(after.row("transactions", id: "lunch")?.rows("splits").first)
        XCTAssertEqual([line.text("categoryId"), line.text("subcategoryId")], ["food", "sc-dining"])
        XCTAssertEqual(after.rows("subcategories").first { $0.text("id") == "sc-dining" }?.text("categoryId"), "food")
    }

    /// V-ios-month on the phone's path: the delete's figures are of this month, the engine's
    /// `summaryMonth`, headed with its year, never the rollover after it that `months` ends with:
    /// on 17 December, December 2026, not January.
    func testTheDeletesFiguresAreOfThisMonthNotTheRolloverAfterIt() throws {
        var budget = try fixture("subcategories")["budget"]
        budget["subcategories"] = .array(budget.rows("subcategories").filter { $0.text("categoryId") != "dining" })
        budget["calculationAsOfMonth"] = .string("2026-12")
        budget["transactions"] = [["id": "lunch", "date": "2026-10-07", "accountId": "card", "payee": "Cafe", "memo": "", "amount": -2_000, "status": "cleared",
                                   "splits": [["categoryId": "dining", "amount": -2_000]], "transferAccountId": .null, "transferStatus": .null]]
        let shown = try NativeCore.engine("categoryReplacementPreview", budget: budget, params: ["id": "dining", "replacement": .string(Unassigned)])
        XCTAssertEqual(shown["months"].array.last?.text("month"), "2027-01")
        let month = try XCTUnwrap(replacementSummary(shown))
        XCTAssertEqual(month.text("month"), "2026-12")
        XCTAssertEqual(Dates.monthLabel(month.text("month")), "December 2026")
        // Nothing moves: no month is named, so no figures.
        XCTAssertNil(replacementSummary(["summaryMonth": .null, "months": [], "used": false]))
    }

    /// A13 on the phone's path: a rule's whole pair is saved, and its preview lists what Apply changes.
    func testARulesPairIsSavedAndItsPreviewIsWhatApplyChanges() throws {
        var budget = try fixture("subcategories")["budget"]
        budget["transactions"] = [["id": "t", "date": "2026-10-07", "accountId": "card", "payee": "BEAN CO 12", "memo": "", "amount": -400, "status": "cleared",
                                   "splits": [["categoryId": .null, "amount": -400]], "transferAccountId": .null, "transferStatus": .null]]
        let rule: JSON = ["id": "r", "match": "bean co", "payee": "Bean Co", "categoryId": "food", "subcategoryId": "sc-coffee"]
        let found = try PayeeRulePreview.read(budget: budget, rule: rule, only: ["r"])
        XCTAssertEqual(found.count, 1)
        XCTAssertEqual(found.transactionIds, ["t"])
        let saved = try NativeCore.engine("workflow", budget: budget, params: ["action": ["type": "savePayeeRule", "rule": rule, "apply": true,
                                                                                            "confirmedPreviewKey": .string(found.key)]])
        let line = try XCTUnwrap(saved.row("transactions", id: "t")?.rows("splits").first)
        XCTAssertEqual([line.text("categoryId"), line.text("subcategoryId")], ["food", "sc-coffee"])
        XCTAssertEqual(saved.rows("payeeRules").first?.text("subcategoryId"), "sc-coffee")
        // Another category without its own subcategory drops the old one, as the editor sends it.
        var changed = rule
        changed["categoryId"] = "dining"
        let moved = try NativeCore.engine("workflow", budget: saved, params: ["action": ["type": "savePayeeRule", "rule": changed]])
        XCTAssertEqual(moved.rows("payeeRules").first?.text("subcategoryId"), "")
    }
}

/// Subcategories as rows under their category in the budget (Request 35,
/// docs/plans/2026-12-17-implementation/subcategory-budget-rows.md): which categories open, the rows'
/// order and figures from the engine's month read, filters, masks, the device's open or closed
/// choice, and adding one from the budget.
@MainActor
final class SubcategoryBudgetRowsTests: XCTestCase {
    private let month = "2026-10"

    override func tearDown() {
        AmountPrivacy.shared.setHidden(false)
        super.tearDown()
    }

    private func fixture(_ name: String) throws -> JSON {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: name, withExtension: "json"))
        return try JSON.parse(Data(contentsOf: url))
    }

    /// The shared budget with A3's purchases (Groceries 450.00 in cash, Coffee 65.00 on the card) and `extra`.
    private func budget(_ extra: [JSON] = []) throws -> JSON {
        let file = try fixture("subcategories")
        var budget = file["budget"]
        budget["transactions"] = .array(file["cases"]["A3"]["transactions"].array + extra)
        return budget
    }

    private func entry(_ id: String, _ amount: Int64, category: String = "food", child: String? = nil, account: String = "cash") -> JSON {
        var split: JSON = ["categoryId": .string(category), "amount": .int(amount)]
        if let child { split["subcategoryId"] = .string(child) }
        return ["id": .string(id), "date": "2026-10-20", "accountId": .string(account), "payee": "Shop", "memo": "", "amount": .int(amount),
                "status": "cleared", "splits": [split], "transferAccountId": .null, "transferStatus": .null]
    }

    /// The budget's read for a category's month, as `BudgetView` makes it: with the category's Activity.
    private func breakdown(_ budget: JSON, _ parent: String = "food") throws -> ActivitySpending {
        let json = try NativeCore.engine("subcategoryBreakdown", budget: budget, params: ReportMath.activitySpendingRequest(parent: parent, month: month))
        return ReportMath.activitySpending(json, activity: try activityOf(budget, parent))
    }

    private func read(_ budget: JSON, _ parent: String = "food") throws -> SubcategoryRead { .done(try breakdown(budget, parent)) }

    private func summary(_ budget: JSON) throws -> JSON {
        try NativeCore.engine("calculate", budget: budget, params: ["month": .string(month), "asOfMonth": .string(month)])
    }

    private func activityOf(_ budget: JSON, _ id: String) throws -> Int64 {
        try summary(budget).rows("categories").first { $0.text("id") == id }?.long("activity") ?? 0
    }

    private func spent(_ cents: Int64) -> String { String(localized: "Spent \(money(cents, "USD"))") }

    private func kinds(_ lines: [SubcategoryLineModel]) -> [SubcategoryLineModel.Kind] { lines.map(\.kind) }

    // MARK: Order, archived rows and No subcategory

    func testRowsComeInSettingsOrderThenArchivedWithSpendingThenNoSubcategoryThenAdd() throws {
        // The old label is archived and has 12.00 this month; 10.00 has no subcategory; Coffee had 5.00 back.
        let budget = try budget([entry("old", -1_200, child: "sc-old"), entry("plain", -1_000), entry("refund", 500, child: "sc-coffee")])
        let index = SubcategoryIndex(budget: budget)
        let lines = SubcategoryRows.lines(index, categoryId: "food", parentName: "Food & Drinks", read: try read(budget))
        XCTAssertEqual(kinds(lines), [.child("sc-groceries"), .child("sc-coffee"), .child("sc-old"), .plain, .add])
        XCTAssertEqual(lines.map(\.name), ["Groceries", "Coffee", "Old label", String(localized: "No subcategory"), String(localized: "Add subcategory")])
        XCTAssertEqual(lines.map(\.archived), [false, false, true, false, false])
        // In Spending's sign: what was spent, less Coffee's refund. Add has no figure.
        XCTAssertEqual(lines.map(\.spent), [45_000, 6_000, 1_200, 1_000, nil])
        XCTAssertEqual(lines.map { SubcategoryRows.figure($0, currency: "USD") }, [spent(45_000), spent(6_000), spent(1_200), spent(1_000), nil])
        XCTAssertEqual(lines.map(\.choice), [.child("sc-groceries"), .child("sc-coffee"), .child("sc-old"), .plain, nil])
        XCTAssertEqual(SubcategoryRows.fold(index, categoryId: "food", closed: [], read: try read(budget)), SubcategoryFold(open: true, count: 3))
    }

    func testAnArchivedSubcategoryWithNoSpendingAndANoSubcategoryWithNoneDontShow() throws {
        let budget = try budget()
        let index = SubcategoryIndex(budget: budget)
        let lines = SubcategoryRows.lines(index, categoryId: "food", parentName: "Food & Drinks", read: try read(budget))
        XCTAssertEqual(kinds(lines), [.child("sc-groceries"), .child("sc-coffee"), .add])
        XCTAssertEqual(SubcategoryRows.fold(index, categoryId: "food", closed: [], read: try read(budget))?.count, 2)
        // An active subcategory with nothing this month still shows, at zero.
        let dining = SubcategoryRows.lines(index, categoryId: "dining", parentName: "Dining Out", read: try read(budget, "dining"))
        XCTAssertEqual(kinds(dining), [.child("sc-lunch"), .add])
        XCTAssertEqual(dining.first?.spent, 0)
        XCTAssertEqual(dining.first.flatMap { SubcategoryRows.figure($0, currency: "USD") }, spent(0))
    }

    func testACategoryWithOnlyArchivedSubcategoriesOpensOnlyWithTheirSpending() throws {
        var quiet = try budget([entry("dine", -2_000, category: "dining")])
        quiet["subcategories"] = .array(quiet["subcategories"].array.map { s in
            var s = s
            if s.text("id") == "sc-lunch" { s["archived"] = true }
            return s
        })
        let index = SubcategoryIndex(budget: quiet)
        // Its chevron waits on the read, so it's read even while closed.
        XCTAssertTrue(SubcategoryRows.wanted(index, closed: ["dining"]).contains("dining"))
        XCTAssertNil(SubcategoryRows.fold(index, categoryId: "dining", closed: [], read: try read(quiet, "dining")))
        // No subcategory alone never shows: a row above it must.
        XCTAssertEqual(SubcategoryRows.lines(index, categoryId: "dining", parentName: "Dining Out", read: try read(quiet, "dining")), [])

        var spent = quiet
        spent["transactions"] = .array(spent["transactions"].array + [entry("lunch", -1_500, category: "dining", child: "sc-lunch")])
        let read = try read(spent, "dining")
        XCTAssertEqual(SubcategoryRows.fold(index, categoryId: "dining", closed: [], read: read), SubcategoryFold(open: true, count: 1))
        let lines = SubcategoryRows.lines(index, categoryId: "dining", parentName: "Dining Out", read: read)
        XCTAssertEqual(kinds(lines), [.child("sc-lunch"), .plain, .add])
        XCTAssertEqual(lines.first?.archived, true)
    }

    func testWhileReadTheNamesShowWithoutFiguresAndAFailedReadShowsNoRows() throws {
        let index = SubcategoryIndex(budget: try budget())
        let pending = SubcategoryRows.lines(index, categoryId: "food", parentName: "Food & Drinks", read: .pending)
        XCTAssertEqual(kinds(pending), [.child("sc-groceries"), .child("sc-coffee"), .add])
        XCTAssertEqual(pending.map(\.spent), [nil, nil, nil])
        XCTAssertEqual(pending.compactMap { SubcategoryRows.figure($0, currency: "USD") }, [], "A figure is never guessed")
        XCTAssertEqual(SubcategoryRows.fold(index, categoryId: "food", closed: [], read: .pending), SubcategoryFold(open: true, count: 2))
        // A read that failed: the chevron stays, with no rows under it.
        XCTAssertEqual(SubcategoryRows.lines(index, categoryId: "food", parentName: "Food & Drinks", read: .failed), [])
        XCTAssertEqual(SubcategoryRows.fold(index, categoryId: "food", closed: [], read: .failed), SubcategoryFold(open: true, count: 2))
        let shown = SubcategoryShown(index: index, closed: [], spending: SubcategorySpending(failed: ["food"]), currency: "USD", month: month)
        XCTAssertEqual(shown.items([row("food")]).map(\.id), ["food"])
    }

    // MARK: The rows add up to Activity

    func testTheRowsAddUpToTheCategorysActivity() throws {
        let budget = try budget([entry("old", -1_200, child: "sc-old"), entry("plain", -1_000), entry("refund", 500, child: "sc-coffee"),
                                 entry("card-plain", -700, account: "card")])
        let index = SubcategoryIndex(budget: budget)
        let activity = try activityOf(budget, "food")
        let lines = SubcategoryRows.lines(index, categoryId: "food", parentName: "Food & Drinks", read: try read(budget))
        XCTAssertEqual(lines.compactMap(\.spent).reduce(0, +), -activity)
        let spent: [Int64] = [45_000, 6_500, -500, 1_200, 1_000, 700]
        XCTAssertEqual(activity, -spent.reduce(0, +))
        XCTAssertEqual(lines.first { $0.kind == .plain }?.spent, 1_700)
    }

    func testNoSubcategoryIsActivityLessTheRowsSoWhatSpendingLeavesOutIsTheCategorysOwn() throws {
        let index = SubcategoryIndex(budget: try budget())
        // Activity -120.00: 100.00 spent (all on Groceries) and 20.00 moved to investments, which Spending leaves out.
        let read = ActivitySpending(total: 10_000, rows: [.init(choice: .child("sc-groceries"), name: "Groceries", archived: false, amount: 10_000)],
                                    excluded: -2_000)
        let lines = SubcategoryRows.lines(index, categoryId: "food", parentName: "Food & Drinks", read: .done(read))
        XCTAssertEqual(kinds(lines), [.child("sc-groceries"), .child("sc-coffee"), .plain, .add])
        XCTAssertEqual(lines.map(\.spent), [10_000, 0, 2_000, nil])
        XCTAssertEqual(lines.compactMap(\.spent).reduce(0, +), 12_000)
        // A refund larger than the spending reads as negative: "Spent -$15.00".
        let refund = ActivitySpending(total: -1_500, rows: [.init(choice: .child("sc-coffee"), name: "Coffee", archived: false, amount: -1_500)], excluded: 0)
        let coffee = SubcategoryRows.lines(index, categoryId: "food", parentName: "Food & Drinks", read: .done(refund))[1]
        XCTAssertEqual(SubcategoryRows.figure(coffee, currency: "USD"), spent(-1_500))
        XCTAssertTrue(spent(-1_500).contains("-"), spent(-1_500))
    }

    // MARK: Filters, hidden categories and the list's rows

    func testRowsFollowTheirCategoryThroughEveryViewAndHiddenOnesAreNotRead() throws {
        let budget = try budget([entry("plain", -1_000)])
        let index = SubcategoryIndex(budget: budget)
        let model = buildBudgetModel(budget: budget, summary: try summary(budget), month: month)
        let rows = model.groups.flatMap(\.rows)
        let spending = SubcategorySpending(byCategory: ["food": try breakdown(budget), "dining": try breakdown(budget, "dining")])
        let shown = SubcategoryShown(index: index, closed: [], spending: spending, currency: "USD", month: month)
        for view in budgetViews.map(\.id) {
            let inView = rows.filter { $0.inView(view) }
            let items = shown.items(inView)
            var parent: String?
            for item in items {
                switch item {
                case .category(let row, _): parent = row.id
                case .sub(let line, _, _): XCTAssertEqual(line.categoryId, parent, "\(view): a row sits under its own category, shown")
                }
            }
            for row in rows where !row.inView(view) {
                XCTAssertFalse(items.contains { if case .sub(let line, _, _) = $0 { line.categoryId == row.id } else { false } }, view)
            }
        }
        // A closed category keeps its chevron and count, and no rows.
        let closed = SubcategoryShown(index: index, closed: ["food"], spending: spending, currency: "USD", month: month).items(rows)
        XCTAssertFalse(closed.contains { if case .sub(let line, _, _) = $0 { line.categoryId == "food" } else { false } })
        XCTAssertTrue(closed.contains { if case .category(let row, let fold) = $0 { row.id == "food" && fold == SubcategoryFold(open: false, count: 2) } else { false } })
        // Hidden categories aren't read while Hidden doesn't show; the payment category never is.
        XCTAssertEqual(SubcategoryRows.wanted(index, closed: []), ["food", "dining"])
        XCTAssertEqual(SubcategoryRows.wanted(index, closed: [], skip: { $0 == "food" }), ["dining"])
        XCTAssertEqual(SubcategoryRows.wanted(index, closed: ["food"]), ["dining"])
    }

    func testAFoldedGroupsCategoriesAreNotReadUntilItsUnfolded() throws {
        var budget = try budget()
        budget["categories"] = .array(budget["categories"].array.map { c in
            var c = c
            if c.text("id") == "dining" { c["group"] = "Fun" }
            return c
        })
        let index = SubcategoryIndex(budget: budget)
        let categories = budget.rows("categories")
        func wanted(showHidden: Bool = false, folded: Set<String>) -> [String] {
            let unseen = SubcategoryRows.unseen(categories, showHidden: showHidden, folded: folded)
            return SubcategoryRows.wanted(index, closed: [], skip: unseen.contains)
        }
        XCTAssertEqual(wanted(folded: []), ["food", "dining"])
        XCTAssertEqual(wanted(folded: ["Fun"]), ["food"], "Dining's group is folded: its rows can't be seen")
        XCTAssertEqual(wanted(folded: ["Everyday", "Fun"]), [])
        // Unfolded, it's read again.
        XCTAssertEqual(wanted(folded: ["Everyday"]), ["dining"])

        // A hidden category is in the hidden categories' group: read only while it shows, unfolded.
        budget["categories"] = .array(budget["categories"].array.map { c in
            var c = c
            if c.text("id") == "dining" { c["hidden"] = true }
            return c
        })
        let hidden = budget.rows("categories")
        XCTAssertEqual(SubcategoryRows.unseen(hidden, showHidden: false, folded: []), ["dining"])
        XCTAssertEqual(SubcategoryRows.unseen(hidden, showHidden: true, folded: [HiddenGroup]), ["dining"])
        XCTAssertEqual(SubcategoryRows.unseen(hidden, showHidden: true, folded: ["Fun"]), [], "Its own group no longer holds it")
    }

    // MARK: Eligibility and masks

    func testOnlyOrdinaryCategoriesOpenAndFiguresAreMaskedAsActivityIs() throws {
        var budget = try budget([entry("plain", -1_000)])
        // A definition under the card's payment category doesn't hold: no chevron, no read, no rows.
        budget["subcategories"] = .array(budget["subcategories"].array + [["id": "sc-bad", "categoryId": "card-payment", "name": "Fees"]])
        let index = SubcategoryIndex(budget: budget)
        XCTAssertFalse(SubcategoryRows.reads(index, "card-payment"))
        XCTAssertNil(SubcategoryRows.fold(index, categoryId: "card-payment", closed: [], read: .pending))
        XCTAssertFalse(SubcategoryRows.wanted(index, closed: []).contains("card-payment"))
        XCTAssertFalse(index.canHaveChildren("card-payment"))

        let food = row("food")
        let spending = SubcategorySpending(byCategory: ["food": try breakdown(budget)])
        func subs(_ items: [BudgetItem]) -> [(figure: String?, spoken: String)] {
            items.compactMap { if case .sub(let line, let figure, let spoken) = $0, line.kind != .add { (figure, spoken) } else { nil } }
        }
        let shown = subs(SubcategoryShown(index: index, closed: [], spending: spending, currency: "USD", month: month).items([food]))
        XCTAssertEqual(shown.first?.figure, spent(45_000))
        let said = ["Groceries", String(localized: "spent \(spokenMoney(45_000, "USD")) in \(Dates.monthLabel(month))"),
                    String(localized: "subcategory of \("Food & Drinks")")]
        XCTAssertEqual(shown.first?.spoken, said.joined(separator: ", "))
        XCTAssertTrue(shown.first?.spoken.contains(Dates.monthLabel(month)) ?? false)
        let add = SubcategoryShown(index: index, closed: [], spending: spending, currency: "USD", month: month).items([food]).last
        if case .sub(_, let figure, let spoken) = add {
            XCTAssertNil(figure)
            XCTAssertEqual(spoken, String(localized: "Add a subcategory to \("Food & Drinks")"))
        } else { XCTFail("Add comes last") }

        AmountPrivacy.shared.setHidden(true)
        let masked = subs(SubcategoryShown(index: index, closed: [], spending: spending, currency: "USD", month: month).items([food]))
        XCTAssertEqual(masked.count, 3)
        for row in masked {
            XCTAssertEqual(row.figure, String(localized: "Spent \(AmountPrivacy.mask)"))
            XCTAssertTrue(row.spoken.contains(String(localized: "Amount hidden")), row.spoken)
            XCTAssertFalse(row.spoken.contains("450") || row.spoken.contains("65") || row.spoken.contains("10.00"), row.spoken)
        }
    }

    private func row(_ id: String) -> CategoryRowModel {
        CategoryRowModel(id: id, name: "Food & Drinks", group: "Everyday", hidden: false, payment: false, tone: .muted, snoozed: false,
                         status: "positive", assigned: 0, assignedText: "", available: 0, availableText: "", underfunded: false,
                         overfunded: false, moved: false)
    }

    // MARK: The device's open or closed choice

    func testOpenByDefaultAndTheChoiceIsKeptPerBudgetOnThisDevice() throws {
        let suite = "SubcategoryBudgetRowsTests"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defaults.removePersistentDomain(forName: suite)
        defer { defaults.removePersistentDomain(forName: suite) }
        XCTAssertEqual(SubcategoryFolds.closed("budget-a", in: defaults), [])
        XCTAssertEqual(SubcategoryFolds.closed(nil, in: defaults), [])
        let closed = SubcategoryFolds.toggled([], "food")
        XCTAssertEqual(closed, ["food"])
        SubcategoryFolds.save(closed, "budget-a", in: defaults)
        XCTAssertEqual(SubcategoryFolds.closed("budget-a", in: defaults), ["food"])
        XCTAssertEqual(SubcategoryFolds.closed("budget-b", in: defaults), [], "Another budget keeps its own")
        // Opened again: nothing is kept.
        SubcategoryFolds.save(SubcategoryFolds.toggled(closed, "food"), "budget-a", in: defaults)
        XCTAssertNil(defaults.object(forKey: SubcategoryFolds.key("budget-a")))
        // It's never part of the budget: a group's folds and this live beside each other on the device.
        XCTAssertNotEqual(SubcategoryFolds.key("budget-a"), "folds.budget-a")
    }

    func testOneReadPerCategoryMonthAndRevision() async throws {
        let reads = SubcategorySpendingReads()
        var asked: [String] = []
        let answer = ActivitySpending(total: 100, rows: [], excluded: 0)
        func read(_ id: String) async throws -> ActivitySpending {
            asked.append(id)
            if id == "broken" { throw AppError("No") }
            return answer
        }
        let first = SubcategoryReadStamp(owner: "a", month: month, version: DayVersion(1))
        var got = try await reads.spending(["food", "dining"], stamp: first, read: read)
        XCTAssertEqual(asked, ["food", "dining"])
        XCTAssertEqual(got.byCategory.count, 2)
        // Another category opened: only it is read.
        got = try await reads.spending(["food", "dining", "broken", "home"], stamp: first, read: read)
        XCTAssertEqual(asked, ["food", "dining", "broken", "home"])
        XCTAssertEqual(got.read("broken"), .failed, "A failed read shows no rows")
        XCTAssertEqual(got.read("home"), .done(answer))
        XCTAssertEqual(got.read("elsewhere"), .pending)
        XCTAssertEqual(got.byCategory.count, 3)
        got = try await reads.spending(["food", "broken"], stamp: first, read: read)
        XCTAssertEqual(asked.count, 4, "Reused until the revision changes; a failure isn't retried meanwhile")
        XCTAssertEqual(got.read("broken"), .failed)
        // A new revision reads again.
        _ = try await reads.spending(["food"], stamp: SubcategoryReadStamp(owner: "a", month: month, version: DayVersion(2)), read: read)
        XCTAssertEqual(asked.last, "food")
        XCTAssertEqual(asked.count, 5)
    }

    func testRowIdsAreToldApartFromCategoriesAndReadBack() {
        for kind: SubcategoryLineModel.Kind in [.child("sc-coffee"), .plain, .add] {
            let id = SubcategoryLineModel.rowId("food", kind)
            XCTAssertEqual(SubcategoryLineModel.parse(id)?.categoryId, "food")
            XCTAssertEqual(SubcategoryLineModel.parse(id)?.kind, kind)
        }
        XCTAssertNil(SubcategoryLineModel.parse("food"))
        XCTAssertNil(SubcategoryLineModel.parse("subcategory\u{1F}food"))
    }

    // MARK: Adding one from the budget

    func testAddingFromTheBudgetIsTheSettingsActionWithItsReviewAndRules() async throws {
        let repository = try await TestLibrary.repository()
        let store = BudgetStore(repository: repository)
        store.createBudget(name: "Rows", currency: "SAR", sample: true, adjust: TestLibrary.olderSample)
        await withCheckedContinuation { done in store.afterPending { done.resume() } }
        var asked: [JSON] = []
        var answer = EditReviewAnswer.later
        store.answerReview = { review in asked.append(review); return answer }
        let groceries = try XCTUnwrap(store.budget?.rows("categories").first { $0.text("name") == "Groceries" }).text("id")
        XCTAssertTrue(store.subcategories.canHaveChildren(groceries))
        XCTAssertNil(SubcategoryRows.fold(store.subcategories, categoryId: groceries, closed: [], read: .pending), "No chevron before the first")

        // The first one needs the newer format: Later saves nothing, approved it's added once.
        let add = SubcategoryActions.create(id: "sc-market", categoryId: groceries, name: "Market")
        XCTAssertEqual(add, ["type": "createSubcategory", "id": "sc-market", "categoryId": .string(groceries), "name": "Market"])
        let before = store.revision
        do { try await store.committingWorkflow(add); XCTFail("Declined") } catch is ReviewDeclined {}
        XCTAssertEqual(asked.last?["approvals"], ["upgrade"])
        XCTAssertEqual(store.revision, before)
        answer = .approve
        try await store.committingWorkflow(add)
        XCTAssertEqual(store.subcategories.activeChildren(groceries).map(\.name), ["Market"])
        // It opens on it, even where the device had it closed before.
        let opened: Set<String> = SubcategoryFolds.toggled([groceries], groceries)
        XCTAssertEqual(SubcategoryRows.fold(store.subcategories, categoryId: groceries, closed: opened, read: .pending), SubcategoryFold(open: true, count: 1))
        XCTAssertTrue(SubcategoryRows.wanted(store.subcategories, closed: opened).contains(groceries))

        // The month's read through the store gives its row, at zero, and Add.
        let json = try await store.query("subcategoryBreakdown", ReportMath.activitySpendingRequest(parent: groceries, month: store.month))
        let activity = store.summary?.rows("categories").first { $0.text("id") == groceries }?.long("activity") ?? 0
        let lines = SubcategoryRows.lines(store.subcategories, categoryId: groceries, parentName: "Groceries",
                                          read: .done(ReportMath.activitySpending(json, activity: activity)))
        XCTAssertEqual(lines.first?.name, "Market")
        XCTAssertEqual(lines.first?.spent, 0)
        XCTAssertEqual(lines.compactMap(\.spent).reduce(0, +), -activity)
        XCTAssertEqual(lines.last?.kind, .add)

        // A second needs no review; a name in use is refused by the engine.
        let reviews = asked.count
        try await store.committingWorkflow(SubcategoryActions.create(id: "sc-bakery", categoryId: groceries, name: "Bakery"))
        XCTAssertEqual(asked.count, reviews)
        do {
            try await store.committingWorkflow(SubcategoryActions.create(id: "sc-market-2", categoryId: groceries, name: " market "))
            XCTFail("A name in use")
        } catch is ReviewDeclined {
            XCTFail("Refused, not reviewed")
        } catch {}
        XCTAssertEqual(store.subcategories.activeChildren(groceries).map(\.name), ["Market", "Bakery"])

        // Rename and Archive are the settings' own.
        let market = try XCTUnwrap(store.subcategories.get("sc-market"))
        XCTAssertNil(SubcategoryActions.rename(market, to: "  "))
        XCTAssertNil(SubcategoryActions.rename(market, to: "Market"))
        try await store.committingWorkflow(try XCTUnwrap(SubcategoryActions.rename(market, to: " Farmers market ")))
        XCTAssertEqual(store.subcategories.get("sc-market")?.name, "Farmers market")
        for s in store.subcategories.activeChildren(groceries) { try await store.committingWorkflow(SubcategoryActions.archive(s, true)) }
        // Archived with nothing spent this month: the chevron goes.
        XCTAssertNil(SubcategoryRows.fold(store.subcategories, categoryId: groceries, closed: [], read: .done(ActivitySpending(total: 0, rows: [], excluded: 0))))
    }
}
