import XCTest
@testable import UrBudget

/// B01 and B04 (Requests 42, 45) on the iPhone: the transaction and schedule forms' category follows
/// the engine's payeeChoices as the desktop's and Android's do, step for step through the shared
/// scenarios (shared/fixtures/payee-choices.json).
final class PayeeChoicesTests: XCTestCase {
    private func fixture() throws -> JSON {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "payee-choices", withExtension: "json"))
        return try JSON.parse(Data(contentsOf: url))
    }

    func testPayeesAreGroupedAsTheEngineGroupsThem() throws {
        let vectors = try fixture()["normalize"].array
        XCTAssertFalse(vectors.isEmpty)
        for pair in vectors { XCTAssertEqual(PayeeChoices.normalize(pair[0].string), pair[1].string, pair[0].string) }
    }

    /// The phone's read command gives the projection the fixture holds, which the desktop and
    /// Android are checked against too.
    func testTheEngineAnswersWithTheSharedProjection() throws {
        let f = try fixture()
        let answer = try NativeCore.engine("payeeChoices", budget: f["budget"])
        XCTAssertEqual(answer, f["projection"])
    }

    func testAPayeeIsLookedUpInItsOwnContextAndDirection() throws {
        let f = try fixture()
        let projection = PayeeChoices.Projection(json: f["projection"])
        func find(_ direction: String, _ payee: String) -> String? { projection.find(PayeeChoices.key("budget", direction, payee))?.text("categoryId") }
        XCTAssertEqual(find("outflow", "  ELECTRICITY "), "bills")
        XCTAssertEqual(find("outflow", "corner market!"), "groceries")
        XCTAssertNil(find("outflow", "Brand new shop"))
        XCTAssertNil(find("outflow", "Employer"))
        XCTAssertEqual(find("inflow", "Employer"), Unassigned)
        XCTAssertNil(projection.find(PayeeChoices.key("offBudget", "outflow", "Electricity")))
        let budget = f["budget"]
        XCTAssertEqual(PayeeChoices.context(budget, account: "checking", transfer: ""), "budget")
        XCTAssertEqual(PayeeChoices.context(budget, account: "house", transfer: ""), "offBudget")
        XCTAssertEqual(PayeeChoices.context(budget, account: "broker", transfer: ""), "offBudget")
        XCTAssertEqual(PayeeChoices.context(budget, account: "checking", transfer: "card"), "transfer")
    }

    func testEverySharedScenarioRunsTheSame() throws {
        let f = try fixture()
        let projection = PayeeChoices.Projection(json: f["projection"])
        let scenarios = f["scenarios"].array
        XCTAssertGreaterThan(scenarios.count, 20)
        for scenario in scenarios {
            let opening = scenario["opening"]
            var c = PayeeChoices.Choice(category: opening.text("categoryId"), provenance: opening.text("provenance"))
            for step in scenario["steps"].array {
                let key = step.has("payee") ? PayeeChoices.key(step.text("context"), step.text("direction"), step.text("payee")) : ""
                let answer = step.flag("loaded", true) ? projection : nil
                switch step.text("do") {
                case "commit": c = PayeeChoices.committed(c, key, answer)
                case "answer": c = PayeeChoices.answered(c, key, projection)
                case "type": c = PayeeChoices.typed(c)
                case "pick": c = PayeeChoices.picked(step.text("categoryId"))
                case "clear": c = PayeeChoices.picked("")
                case "reevaluate": c = PayeeChoices.reevaluated(c, key, answer)
                case "save": c = PayeeChoices.saving(c, key, answer)
                case "reset": c = PayeeChoices.reset()
                case "restore": c = PayeeChoices.restored(step["draft"])
                default: XCTFail("unknown step \(step.serialized())")
                }
                let expect = step["expect"]
                let place = "\(scenario.text("name")): \(step.serialized())"
                XCTAssertEqual(c.category, expect.text("categoryId"), place)
                XCTAssertEqual(c.provenance, expect.text("provenance"), place)
                if expect.has("subcategoryId") {
                    XCTAssertEqual(c.subcategory, expect["subcategoryId"].isNull ? nil : expect.text("subcategoryId"), place)
                }
            }
        }
    }

    func testACarriedFormKeepsWhereItsCategoryCameFrom() throws {
        let projection = PayeeChoices.Projection(json: try fixture()["projection"])
        let suggested = PayeeChoices.committed(PayeeChoices.reset(), PayeeChoices.key("budget", "outflow", "Electricity"), projection)
        XCTAssertEqual(suggested.draft, ["categoryId": "bills", "provenance": "suggested", "key": "budget|outflow|electricity"])
        // Taken up again, it waits for the engine's answer, then still follows the payee.
        let restored = PayeeChoices.restored(suggested.draft)
        XCTAssertEqual(restored.pending, "budget|outflow|electricity")
        let answered = PayeeChoices.answered(restored, "budget|outflow|electricity", projection)
        XCTAssertEqual(PayeeChoices.committed(answered, PayeeChoices.key("budget", "outflow", "Corner Market"), projection).category, "groceries")
        // One kept before choices had a source, with a category, was chosen on purpose.
        XCTAssertEqual(PayeeChoices.restored(["categoryId": "bills"]).provenance, "manual")
        XCTAssertEqual(PayeeChoices.restored(nil), PayeeChoices.Choice())
    }

    func testAFormOpensOnWhatItWasGiven() {
        XCTAssertEqual(PayeeChoices.opening(isNew: true, splits: 0, own: "", preset: "groceries"), PayeeChoices.Choice(category: "groceries", provenance: "preset"))
        XCTAssertEqual(PayeeChoices.opening(isNew: true, splits: 0, own: ""), PayeeChoices.Choice())
        XCTAssertEqual(PayeeChoices.opening(isNew: false, splits: 1, own: ""), PayeeChoices.Choice(provenance: "existing"))
        XCTAssertEqual(PayeeChoices.opening(isNew: false, splits: 2, own: "bills").provenance, "split")
        XCTAssertEqual(PayeeChoices.collapsed(isNew: false, "gifts"), PayeeChoices.Choice(category: "gifts", provenance: "existing"))
        XCTAssertEqual(PayeeChoices.collapsed(isNew: true, "gifts"), PayeeChoices.Choice(category: "gifts", provenance: "manual"))
        XCTAssertEqual(PayeeChoices.collapsed(isNew: true, ""), PayeeChoices.Choice())
    }

    /// A saved schedule opens on its own category, which no payee's suggestion replaces.
    func testASavedScheduleKeepsItsOwnCategory() throws {
        let budget = try fixture()["budget"]
        let one: JSON = ["id": "s", "nextDate": "2026-12-20", "frequency": "monthly",
                         "transaction": ["accountId": "checking", "payee": "Electricity", "amount": -5000, "splits": [["id": "l1", "categoryId": "gifts", "amount": -5000]]]]
        let opening = ScheduleOpening(schedule: one, budget: budget)
        XCTAssertEqual(opening.choice, PayeeChoices.Choice(category: "gifts", provenance: "existing"))
        XCTAssertFalse(opening.choice.follows)
        XCTAssertEqual(ScheduleOpening(schedule: nil, budget: budget).choice, PayeeChoices.Choice())
    }
}

/// A16 (Request 35) on the iPhone: split lines keep their own saved line. The first line starts from
/// the line there was, a new line starts clean, and one category again keeps the line that's left,
/// even when it's the new one. The transaction and schedule forms build their lines with these.
final class SplitIdentityTests: XCTestCase {
    private let saved: JSON = ["id": "s1", "categoryId": "bills", "amount": -9000, "memo": "meter",
                               "bankImportIds": ["bank-1"], "reimburses": "x", "subcategoryId": "sc-x", "loanCharge": ["kind": "interest"]]

    private func carriesNothing(_ line: JSON, _ file: StaticString = #filePath, _ lineNumber: UInt = #line) {
        for key in SplitIdentity.unique { XCTAssertFalse(line.has(key), "\(key) in \(line.serialized())", file: file, line: lineNumber) }
    }

    func testTheSavedLineKeepsWhatItCarries() {
        let line = SplitIdentity.kept(saved, category: "bills")
        for key in ["id", "bankImportIds", "reimburses", "subcategoryId", "loanCharge", "memo"] { XCTAssertEqual(line[key], saved[key], key) }
    }

    func testTakingTheFirstLineAwayKeepsTheNewOneClean() {
        // The line left is a new one: nothing of the saved line comes with it.
        let left = SplitIdentity.surviving(original: [:], memo: "")
        XCTAssertNil(left)
        carriesNothing(SplitIdentity.kept(left, category: "groceries"))
        // A new line's memo stays with it, and only that.
        let memo = SplitIdentity.surviving(original: [:], memo: "kept")
        XCTAssertEqual(memo, ["memo": "kept"])
        carriesNothing(SplitIdentity.kept(memo, category: "groceries"))
    }

    func testTakingTheNewLineAwayKeepsTheSavedOneWhole() throws {
        let left = try XCTUnwrap(SplitIdentity.surviving(original: saved, memo: "meter"))
        XCTAssertEqual(left, saved)
        XCTAssertEqual(SplitIdentity.surviving(original: saved, memo: "changed")?["memo"], "changed")
    }

    func testAnotherParentDropsTheOldDetail() {
        let moved = SplitIdentity.kept(saved, category: "groceries")
        XCTAssertFalse(moved.has("subcategoryId"))
        XCTAssertEqual(moved["id"], "s1")
        XCTAssertFalse(SplitIdentity.kept(saved, category: Unassigned).has("subcategoryId"))
        XCTAssertEqual(SplitIdentity.kept(nil, category: "bills"), [:])
    }

    /// A saved schedule's lines open with their own saved lines, which saving writes back.
    func testAScheduleOpensWithItsLinesSavedLines() throws {
        let budget = try JSON.parse(Data(contentsOf: XCTUnwrap(Bundle(for: Self.self).url(forResource: "payee-choices", withExtension: "json"))))["budget"]
        let schedule: JSON = ["id": "s", "nextDate": "2026-12-20", "frequency": "monthly",
                              "transaction": ["accountId": "checking", "payee": "Costco", "amount": -9000,
                                              "splits": [saved, ["id": "s2", "categoryId": "groceries", "amount": 0]]]]
        let opening = ScheduleOpening(schedule: schedule, budget: budget)
        XCTAssertEqual(opening.splits.map { $0.original.text("id") }, ["s1", "s2"])
        XCTAssertEqual(opening.choice.provenance, "split")
    }
}
