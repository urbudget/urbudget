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
