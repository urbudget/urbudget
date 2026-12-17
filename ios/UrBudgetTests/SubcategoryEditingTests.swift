import XCTest
@testable import UrBudget

/// Request 35 in the iPhone's editors (A2, A8, A16, A20, A26): what the forms write for a line's
/// subcategory, what the register shows and what brief 08's filters match, on the shared budget
/// (shared/fixtures/subcategories.json): Food & Drinks has Groceries, Coffee and an archived Old label.
final class SubcategoryEditingTests: XCTestCase {
    private func fixture(_ name: String) throws -> JSON {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: name, withExtension: "json"))
        return try JSON.parse(Data(contentsOf: url))
    }
    private func tx(_ account: String = "cash", transfer: String? = nil) -> JSON {
        ["id": "t", "accountId": .string(account), "transferAccountId": JSON.text(orNull: transfer)]
    }
    private func line(_ category: String, _ child: String) -> JSON { ["categoryId": .string(category), "subcategoryId": .string(child)] }

    func testPathsIsolateEachName() {
        XCTAssertEqual(subcategoryPath("Food & Drinks", "Coffee"), "\u{2068}Food & Drinks\u{2069} › \u{2068}Coffee\u{2069}")
    }

    func testLinesShowTheirPathWhileTheChildHolds() throws {
        let lines = try fixture("subcategories")["lines"]["budget"]
        let index = SubcategoryIndex(budget: lines)
        for want in try fixture("subcategories-expected")["lines"].rows("resolutions") {
            let t = try XCTUnwrap(lines.row("transactions", id: want.text("transaction")))
            let line = t["splits"].array[Int(want.long("line"))]
            let shown = index.lineName(transaction: t, line: line)
            if want.text("resolution") == "valid" {
                let path = want["path"].array.map(\.string)
                XCTAssertEqual(shown, subcategoryPath(path[0], path[1]), want.serialized())
            } else {
                let category = line.text("categoryId")
                XCTAssertEqual(shown, category.isEmpty ? nil : lines.row("categories", id: category)?.text("name"), want.serialized())
            }
        }
        // Same-named children of one parent are told apart by their place.
        XCTAssertEqual(index.children("dining").map(index.displayName), ["Snacks (2)", "snacks  (1)"])
    }

    func testSelectorsMatchA4AsTheEngineDoes() throws {
        var budget = try fixture("subcategories")["budget"]
        budget["transactions"] = try fixture("subcategories")["cases"]["A4"]["transactions"]
        let index = SubcategoryIndex(budget: budget)
        for want in try fixture("subcategories-expected")["cases"]["A4"].rows("selectors") {
            let s = want["selector"]
            let selector = SubcategorySelector(categoryId: s.text("categoryId"), detail: SubcategorySelector.Detail(rawValue: s.text("detail", "all"))!,
                                               subcategoryId: s.text("subcategoryId").isEmpty ? nil : s.text("subcategoryId"))
            var found: [String] = []
            for t in budget.rows("transactions") {
                for (i, line) in t["splits"].array.enumerated() where index.matches(transaction: t, line: line, selector: selector) {
                    found.append("\(t.text("id")):\(i)")
                }
            }
            XCTAssertEqual(found, want["lines"].array.map(\.string), s.serialized())
        }
    }

    /// Review 5, A5-02 (section 10): a child found by a search is read with its path, its
    /// category's Available named as the category's, and whether it's the line's own; the figure
    /// is "Amount hidden" while amounts are hidden, as the desktop's option reads.
    @MainActor
    func testASearchedChildIsReadWithItsCategorysAvailableAndWhetherItsChosen() {
        AmountPrivacy.shared.setHidden(false)
        defer { AmountPrivacy.shared.setHidden(false) }
        let path = subcategoryPath("Food & Drinks", "Coffee")
        let found = CategoryPicker.childSpeech(path: path, archived: false, category: "Food & Drinks", available: 12_000, currency: "USD", chosen: true)
        XCTAssertEqual(found.label, path)
        XCTAssertEqual(found.value, "\(String(localized: "Available in \("Food & Drinks")")), \(exactMoney(12_000, "USD"))")
        XCTAssertTrue(found.value.hasPrefix("Available in Food & Drinks"))
        XCTAssertTrue(found.selected)
        // Under its category (no search) the figure is the category row's: the child says its path and state alone.
        let listed = CategoryPicker.childSpeech(path: path, archived: true, category: "Food & Drinks", available: nil, currency: "USD", chosen: false)
        XCTAssertEqual(listed.value, String(localized: "Archived"))
        XCTAssertFalse(listed.selected)
        // Hidden amounts: the owner stays, the figure doesn't.
        AmountPrivacy.shared.setHidden(true)
        let hidden = CategoryPicker.childSpeech(path: path, archived: false, category: "Food & Drinks", available: 12_000, currency: "USD", chosen: false)
        XCTAssertEqual(hidden.value, "\(String(localized: "Available in \("Food & Drinks")")), \(String(localized: "Amount hidden"))")
        XCTAssertFalse(hidden.value.contains("120"))
    }

    func testWhereAChildCanGoAndWhichAreOffered() throws {
        let index = SubcategoryIndex(budget: try fixture("subcategories")["budget"])
        XCTAssertTrue(index.carries(account: "cash", transfer: nil))
        XCTAssertFalse(index.carries(account: "cash", transfer: "card"))
        XCTAssertEqual(index.activeChildren("food").map(\.id), ["sc-groceries", "sc-coffee"])
        XCTAssertEqual(index.activeChildren("card-payment"), [])
    }

    func testAChildIsSavedOnlyWhereItHoldsAndASuggestionOnlyWhileActive() throws {
        let index = SubcategoryIndex(budget: try fixture("subcategories")["budget"])
        XCTAssertEqual(index.childToSave(transaction: tx(), line: line("food", "sc-coffee"), saved: nil), "sc-coffee")
        // A26: another category's child, or none where the line can't carry one.
        XCTAssertNil(index.childToSave(transaction: tx(), line: line("dining", "sc-coffee"), saved: nil))
        XCTAssertNil(index.childToSave(transaction: tx("cash", transfer: "card"), line: line("food", "sc-coffee"), saved: nil))
        // A8: an archived one isn't a new choice from a suggestion; the line's own stays as it was.
        XCTAssertNil(index.childToSave(transaction: tx(), line: line("food", "sc-old"), saved: nil, activeOnly: true))
        XCTAssertEqual(index.childToSave(transaction: tx(), line: line("food", "sc-old"), saved: line("food", "sc-old")), "sc-old")
        XCTAssertEqual(index.childToSave(transaction: tx(), line: line("food", "sc-gone"), saved: line("food", "sc-gone")), "sc-gone")
        XCTAssertNil(index.childToSave(transaction: tx(), line: line("food", "sc-gone"), saved: line("dining", "sc-gone")))
    }

    func testLinesCarryTheChildAndAnotherCategoryDropsIt() {
        let saved: JSON = ["id": "s1", "categoryId": "food", "subcategoryId": "sc-coffee", "amount": -4000, "bankImportIds": ["b1"]]
        // A16: changing only the child keeps the rest of the line.
        let relabeled = SplitIdentity.withChild(SplitIdentity.kept(saved, category: "food"), "sc-groceries")
        XCTAssertEqual(relabeled.text("subcategoryId"), "sc-groceries")
        XCTAssertEqual(relabeled.text("id"), "s1")
        XCTAssertEqual(relabeled["bankImportIds"].array.first?.string, "b1")
        XCTAssertFalse(SplitIdentity.withChild(saved, nil).has("subcategoryId"))
        XCTAssertEqual(SplitIdentity.child(saved, category: "food"), "sc-coffee")
        XCTAssertNil(SplitIdentity.child(saved, category: "dining"))
        XCTAssertNil(SplitIdentity.child(saved, category: Unassigned))
    }

    /// A saved line opens with its own child, a split taken back keeps the line's, and a child chosen by hand
    /// survives a payee edit (B04).
    func testChoicesCarryTheChild() {
        let opened = PayeeChoices.opening(isNew: false, splits: 1, own: "food", ownChild: "sc-old")
        XCTAssertEqual(opened, PayeeChoices.Choice(category: "food", provenance: "existing", subcategory: "sc-old"))
        XCTAssertNil(PayeeChoices.opening(isNew: false, splits: 2, own: "food", ownChild: "sc-old").subcategory)
        XCTAssertEqual(PayeeChoices.collapsed(isNew: true, "food", subcategory: "sc-coffee"), PayeeChoices.Choice(category: "food", provenance: "manual", subcategory: "sc-coffee"))
        let manual = PayeeChoices.picked("food", subcategory: "sc-groceries")
        XCTAssertEqual(PayeeChoices.committed(manual, "k", nil), manual)
    }

    /// A schedule's kept draft brings its line's child back: the choice's draft, restored, is the same choice.
    func testARestoredScheduleDraftKeepsItsChild() throws {
        let budget = try fixture("subcategories")["budget"]
        let schedule: JSON = ["id": "s", "nextDate": "2026-12-20", "frequency": "monthly",
                              "transaction": ["accountId": "cash", "payee": "Cafe", "amount": -500,
                                              "splits": [["id": "l1", "categoryId": "food", "subcategoryId": "sc-coffee", "amount": -500]]]]
        let opening = ScheduleOpening(schedule: schedule, budget: budget)
        XCTAssertEqual(opening.choice.subcategory, "sc-coffee")
        XCTAssertEqual(PayeeChoices.restored(opening.choice.draft), opening.choice)
        let split: JSON = ["id": "s", "nextDate": "2026-12-20", "frequency": "monthly",
                           "transaction": ["accountId": "cash", "amount": -900,
                                           "splits": [["id": "a", "categoryId": "food", "subcategoryId": "sc-coffee", "amount": -500],
                                                      ["id": "b", "categoryId": "food", "amount": -400]]]]
        XCTAssertEqual(ScheduleOpening(schedule: split, budget: budget).splits.map(\.subcategory), ["sc-coffee", nil])
    }
}
