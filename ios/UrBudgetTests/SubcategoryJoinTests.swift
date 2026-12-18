import XCTest
@testable import UrBudget

/// Brief 03 wave 3 (Requests 35 and 51): the pieces joined on the iPhone, on the shared budget
/// (shared/fixtures/subcategories.json) and on a store over the real engine. The save-time hint for a
/// category cleared on purpose (03b's `keepCategory`), the first subcategory reaching 01's upgrade
/// review, 03b's previews gone stale answered by their sheets and never by a review, A2 and A3 as the
/// budget shows them, A10's clear, change parent and hide, A21's register scope and a definition-only
/// rename, Spending by subcategory beside a category's Activity, Over time's pinned month, and the
/// sync conflict viewer's paths.
@MainActor
final class SubcategoryJoinTests: XCTestCase {
    private func fixture(_ name: String) throws -> JSON {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: name, withExtension: "json"))
        return try JSON.parse(Data(contentsOf: url))
    }
    private func budget(_ name: String? = nil) throws -> JSON {
        let file = try fixture("subcategories")
        var budget = file["budget"]
        if let name { budget["transactions"] = file["cases"][name]["transactions"] }
        return budget
    }
    private func settled(_ store: BudgetStore) async { await withCheckedContinuation { done in store.afterPending { done.resume() } } }

    // MARK: Item 1: brief 03b's keepCategory

    func testACategoryClearedOnPurposeIsSentWithTheHintOnlyForANewEntry() {
        // Cleared by hand: the hint. Never chosen, Unassigned, a category, or an edit of a saved entry: none.
        XCTAssertTrue(PayeeChoices.clearedOnPurpose(PayeeChoices.picked(""), isNew: true))
        XCTAssertFalse(PayeeChoices.clearedOnPurpose(PayeeChoices.picked(""), isNew: false))
        XCTAssertFalse(PayeeChoices.clearedOnPurpose(PayeeChoices.Choice(), isNew: true))
        XCTAssertFalse(PayeeChoices.clearedOnPurpose(PayeeChoices.picked(Unassigned), isNew: true))
        XCTAssertFalse(PayeeChoices.clearedOnPurpose(PayeeChoices.picked("food", subcategory: "sc-coffee"), isNew: true))
        XCTAssertEqual(PayeeChoices.keepCategory, "keepCategory")
    }

    // MARK: Item 6: the review, and the sheets' own refusals

    func testTheFirstSubcategoryIsReviewedAndStalePreviewsAreTheSheetsToAnswer() async throws {
        let repository = try await TestLibrary.repository()
        let store = BudgetStore(repository: repository)
        store.createBudget(name: "Joined", currency: "SAR", sample: true, adjust: TestLibrary.olderSample)
        await settled(store)
        var asked: [JSON] = []
        var answer = EditReviewAnswer.later
        store.answerReview = { review in asked.append(review); return answer }
        let categories = try XCTUnwrap(store.budget?.rows("categories"))
        func id(_ name: String) throws -> String { try XCTUnwrap(categories.first { $0.text("name") == name }).text("id") }
        let groceries = try id("Groceries"), dining = try id("Dining out"), gifts = try id("Gifts")

        // (a) The manager's first subcategory needs the newer format: Later saves nothing; approved, it's added once.
        let add: JSON = ["type": "createSubcategory", "id": "sc-join", "categoryId": .string(groceries), "name": "Market"]
        let before = store.revision
        do { try await store.committingWorkflow(add); XCTFail("Declined") } catch is ReviewDeclined {}
        XCTAssertEqual(asked.last?["approvals"], ["upgrade"])
        XCTAssertEqual(store.revision, before)
        XCTAssertTrue(store.budget?.rows("subcategories").isEmpty ?? true)
        answer = .approve
        try await store.committingWorkflow(add)
        XCTAssertEqual(store.subcategories.activeChildren(groceries).map(\.id), ["sc-join"])

        // (b) A preview gone stale is refused with its code, for the sheet to read again: no review is asked.
        let expense: JSON = ["id": "x1", "date": .string(Dates.today), "accountId": "sample-checking", "payee": "Market", "memo": "",
                             "amount": -9_000, "status": "cleared", "transferAccountId": .null, "transferStatus": .null,
                             "splits": [["categoryId": .string(groceries), "amount": -9_000]]]
        try await store.saveTransaction(expense)
        let reviews = asked.count
        let stale: [(String, JSON)] = [
            ("reimburse", ["expenseId": "x1", "amount": 1_000, "confirmedPreviewKey": "old",
                           "deposit": ["id": "d1", "accountId": "sample-checking", "date": .string(Dates.today), "payee": "Friend", "memo": "", "status": "uncleared"]]),
            ("workflow", ["action": ["type": "deleteCategory", "id": .string(gifts), "replacement": .string(dining), "confirmedPreviewKey": "old"]]),
            ("workflow", ["action": ["type": "savePayeeRule", "rule": ["id": "r1", "match": "MARKET", "payee": "Market", "categoryId": .string(groceries)],
                                     "apply": true, "confirmedPreviewKey": "old"]]),
        ]
        for (method, params) in stale {
            let revision = store.revision
            do {
                try await store.committing(method, params)
                XCTFail("\(method) \(params.serialized())")
            } catch is ReviewDeclined {
                XCTFail("Reviewed: \(params.serialized())")
            } catch {
                XCTAssertTrue(error.localizedDescription.hasPrefix(EngineCodes.stale), error.localizedDescription)
                XCTAssertFalse(BudgetStore.readable(error).hasPrefix(EngineCodes.stale))
            }
            XCTAssertEqual(asked.count, reviews, params.serialized())
            XCTAssertEqual(store.revision, revision)
        }
        XCTAssertNotNil(store.budget?.row("categories", id: gifts))
        XCTAssertTrue(store.budget?.rows("payeeRules").isEmpty ?? true)
        // Sent with a review's key, the same code is that review gone stale: reviewed again.
        struct Refused: LocalizedError { var errorDescription: String? }
        XCTAssertTrue(EditReview.needsReview(Refused(errorDescription: "STALE_PREVIEW: x"), keySent: true))
        XCTAssertFalse(EditReview.needsReview(Refused(errorDescription: "STALE_PREVIEW: x")))
    }

    func testTheHintReachesTheEngineAndARuleStillRenames() async throws {
        let repository = try await TestLibrary.repository()
        let store = BudgetStore(repository: repository)
        store.createBudget(name: "Kept", currency: "SAR", sample: true)
        await settled(store)
        store.answerReview = { _ in .approve }
        let groceries = try XCTUnwrap(store.budget?.rows("categories").first { $0.text("name") == "Groceries" }).text("id")
        try await store.committingWorkflow(["type": "savePayeeRule", "rule": ["id": "r1", "match": "corner shop", "payee": "Corner Shop",
                                                                               "categoryId": .string(groceries)]])
        func entry(_ id: String, keep: Bool) -> JSON {
            var t: JSON = ["id": .string(id), "date": .string(Dates.today), "accountId": "sample-checking", "payee": "CORNER SHOP 12",
                           "importedPayee": "CORNER SHOP 12", "memo": "", "amount": -400, "status": "uncleared",
                           "transferAccountId": .null, "transferStatus": .null, "splits": [["categoryId": .null, "amount": -400]]]
            if keep { t[PayeeChoices.keepCategory] = true }
            return t
        }
        try await store.saveTransaction(entry("kept", keep: true))
        try await store.saveTransaction(entry("filled", keep: false))
        let kept = try XCTUnwrap(store.budget?.row("transactions", id: "kept"))
        let filled = try XCTUnwrap(store.budget?.row("transactions", id: "filled"))
        // The rule still renames; the category cleared on purpose stays cleared, and the hint is never stored.
        XCTAssertEqual(kept.text("payee"), "Corner Shop")
        XCTAssertTrue(kept["splits"].array.first?["categoryId"].isNull ?? false)
        XCTAssertFalse(kept.has(PayeeChoices.keepCategory))
        XCTAssertEqual(filled["splits"].array.first?.text("categoryId"), groceries)
    }

    // MARK: Item 7: A2, A3, A10, A14's hiding and A21

    func testA2AndA3ReadOnTheBudgetAsTheParentsFiguresOnly() throws {
        let file = try fixture("subcategories")
        let expected = try fixture("subcategories-expected")["cases"]
        let month = file.text("month")
        for (name, status) in [("A2", "positive"), ("A3", "credit")] {
            let budget = try budget(name)
            let want = expected[name]
            let summary = try NativeCore.engine("calculate", budget: budget, params: ["month": .string(month), "asOfMonth": .string(month)])
            let rows = summary.rows("categories")
            let food = try XCTUnwrap(rows.first { $0.text("id") == "food" })
            XCTAssertEqual(food.long("activity"), want["food"].long("activity"), name)
            XCTAssertEqual(food.long("available"), want["food"].long("available"), name)
            XCTAssertEqual(food.long("creditOverspending"), want["food"].long("creditOverspending"), name)
            XCTAssertEqual(rows.first { $0.text("id") == "card-payment" }?.long("available"), want["cardPayment"].long("available"), name)
            let state = CategoryStatus(category: try XCTUnwrap(budget.row("categories", id: "food")), summary: food, month: month)
            XCTAssertEqual(state.status, status, name)
            XCTAssertEqual(state.indicator, want["food"].text("indicator"), name)
            // Only the parent has figures and a warning: no child has a row of its own.
            XCTAssertFalse(rows.contains { $0.text("id").hasPrefix("sc-") }, name)
            // Changing only the child changes no figure.
            var relabeled = budget
            var transactions = relabeled["transactions"].array
            var first = transactions[0]
            var splits = first["splits"].array
            splits[0]["subcategoryId"] = "sc-groceries"
            first["splits"] = .array(splits)
            transactions[0] = first
            relabeled["transactions"] = .array(transactions)
            let again = try NativeCore.engine("calculate", budget: relabeled, params: ["month": .string(month), "asOfMonth": .string(month)])
            XCTAssertEqual(again.rows("categories").first { $0.text("id") == "food" }, food, name)
        }
    }

    func testA10ClearAndAnotherParentLeaveNoChildBehind() throws {
        let index = SubcategoryIndex(budget: try budget())
        let saved: JSON = ["id": "s1", "categoryId": "food", "subcategoryId": "sc-coffee", "amount": -4000]
        let tx: JSON = ["id": "t", "accountId": "cash", "transferAccountId": .null]
        // Cleared: the editor keeps no child for a line with no category.
        var cleared = SplitIdentity.kept(saved, category: "")
        cleared["categoryId"] = .null
        XCTAssertFalse(SplitIdentity.withChild(cleared, nil).has("subcategoryId"))
        XCTAssertNil(SplitIdentity.child(saved, category: ""))
        // Another parent: none of the old one's; that parent's own child only as chosen; never a crossed pair.
        XCTAssertFalse(SplitIdentity.kept(saved, category: "dining").has("subcategoryId"))
        XCTAssertNil(index.childToSave(transaction: tx, line: ["categoryId": "dining", "subcategoryId": "sc-coffee"], saved: saved))
        XCTAssertEqual(index.childToSave(transaction: tx, line: ["categoryId": "dining", "subcategoryId": "sc-lunch"], saved: saved), "sc-lunch")
    }

    func testA14HidingTheParentKeepsEveryLinesPairAndPath() throws {
        let budget = try budget("A2")
        // What the category sheet's Hide saves: the record with the flag, nothing else.
        var hidden = budget
        var categories = hidden["categories"].array
        let at = try XCTUnwrap(categories.firstIndex { $0.text("id") == "food" })
        categories[at]["hidden"] = true
        hidden["categories"] = .array(categories)
        XCTAssertEqual(hidden["transactions"], budget["transactions"])
        XCTAssertEqual(hidden["subcategories"], budget["subcategories"])
        let index = SubcategoryIndex(budget: hidden)
        let t = hidden["transactions"].array[0]
        let line = t["splits"].array[0]
        XCTAssertEqual(index.lineName(transaction: t, line: line), subcategoryPath("Food & Drinks", "Coffee"))
        XCTAssertEqual(index.childToSave(transaction: t, line: line, saved: line), "sc-coffee")
    }

    func testA21TheRegistersScopeFollowsItsDatesAndARenameLeavesNoStaleChoice() throws {
        let budget = try budget("A3")
        let index = RegisterIndex(budget: budget)
        var coffee = RegisterIndex.Filter()
        coffee.category = "food"
        coffee.subcategory = "sc-coffee"
        coffee.from = "2026-10-01"
        coffee.through = "2026-10-31"
        XCTAssertEqual(index.matching(coffee).map(\.id), ["a3-coffee"])
        var groceries = coffee
        groceries.subcategory = "sc-groceries"
        XCTAssertEqual(index.matching(groceries).map(\.id), ["a3-groceries"])
        // Other dates: worked out again, not the set from before.
        var early = coffee
        early.through = "2026-10-05"
        XCTAssertTrue(index.matching(early).isEmpty)
        // A definition-only rename: the same choice by id, shown by its new name.
        var renamed = budget
        var children = renamed["subcategories"].array
        let at = try XCTUnwrap(children.firstIndex { $0.text("id") == "sc-coffee" })
        children[at]["name"] = "Café"
        renamed["subcategories"] = .array(children)
        XCTAssertEqual(RegisterIndex(budget: renamed).matching(coffee).map(\.id), ["a3-coffee"])
        let t = try XCTUnwrap(renamed.row("transactions", id: "a3-coffee"))
        XCTAssertEqual(SubcategoryIndex(budget: renamed).lineName(transaction: t, line: t["splits"].array[0]), subcategoryPath("Food & Drinks", "Café"))
        XCTAssertEqual(SubcategoryChoice.child("sc-coffee").current(in: SubcategoryIndex(budget: renamed), parent: "food"), .child("sc-coffee"))
    }

    // MARK: Item 3: Spending by subcategory beside Activity

    func testActivityBySubcategoryIsTheMonthsSpendingWithWhatItLeavesOut() throws {
        let request = ReportMath.activitySpendingRequest(parent: "food", month: "2026-10")
        XCTAssertEqual(request.text("from"), "2026-10")
        XCTAssertEqual(request.text("to"), "2026-10")
        XCTAssertEqual(request["accountIds"].array.count, 0)
        XCTAssertEqual(request["categoryIds"].array.count, 0)
        XCTAssertEqual(request.text("parentCategoryId"), "food")
        XCTAssertFalse(request.has("subcategory"))
        // The engine's answer for A3, beside Activity as the budget counts it.
        let budget = try budget("A3")
        let answer = try NativeCore.engine("subcategoryBreakdown", budget: budget, params: request)
        let spending = ReportMath.activitySpending(answer, activity: -51_500)
        XCTAssertEqual(spending.total, 51_500)
        XCTAssertEqual(spending.excluded, 0)
        XCTAssertEqual(spending.rows.first { $0.choice == .child("sc-coffee") }?.amount, 6_500)
        XCTAssertEqual(spending.rows.first { $0.choice == .child("sc-groceries") }?.amount, 45_000)
        // Money moved to an investment account counts in Activity, not in Spending: said, not hidden.
        XCTAssertEqual(ReportMath.activitySpending(answer, activity: -53_500).excluded, -2_000)
        let named = ReportMath.activitySpending(["total": 100, "rows": [["subcategoryId": "sc-old", "name": "Old label", "archived": true, "amount": 100],
                                                                        ["subcategoryId": .null, "amount": 0]]], activity: -100)
        XCTAssertEqual(named.rows.map(\.name), ["Old label", "No subcategory"])
        XCTAssertEqual(named.rows.map(\.choice), [.child("sc-old"), .plain])
        XCTAssertEqual(named.rows.map(\.archived), [true, false])
    }

    // MARK: Item 4: Over time's pinned month

    func testAPinnedMonthOnOverTimeListsItsCategoriesEachOpeningThatMonth() {
        let request = ReportMath.drillMonths(ReportDrillTarget(title: "Rent", dimension: "category", key: "c3", from: "2026-09-01", to: "2026-09-30"))
        XCTAssertEqual(request?.from, "2026-09")
        XCTAssertEqual(request?.to, "2026-09")
        XCTAssertNil(ReportMath.drillMonths(ReportDrillTarget(title: "Rent", dimension: "category", key: "c3")))
        XCTAssertNil(ReportMath.drillMonths(ReportDrillTarget(title: "1 Sep", dimension: "day", key: "2026-09-01", from: "2026-09-01", to: "2026-09-01")))
    }

    // MARK: Item 5: the sync conflict viewer's paths

    func testConflictPathsGoThroughTheIsolatingHelper() {
        XCTAssertEqual(conflictCategory(["type": "categoryPath", "category": "Food", "subcategory": "Coffee"]), subcategoryPath("Food", "Coffee"))
        XCTAssertEqual(conflictCategory("Rent"), "Rent")
        XCTAssertNil(conflictCategory(.null))
    }
}
