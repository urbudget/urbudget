import XCTest
@testable import UrBudget

/// The "Needs you" card under Unassigned: which rows it has, in what order, and the tips that
/// give way to them.
@MainActor
final class NeedsYouTests: XCTestCase {
    override func setUp() {
        Money.configure(budget: ["currency": "USD"])
    }

    private func row(_ id: String, _ available: Int64, name: String? = nil, hidden: Bool = false) -> CategoryRowModel {
        CategoryRowModel(id: id, name: name ?? id, group: "Everyday", hidden: hidden, payment: false, tone: .muted, snoozed: false, status: "", assigned: 0,
                         assignedText: "", available: available, availableText: "", underfunded: false, overfunded: false, moved: false)
    }

    private func model(_ groups: [GroupModel], waiting: Uncategorized.Counts? = nil, short: [(month: String, amount: Int64)] = [],
                       future: Int64 = 0, ahead: Int64 = 0) -> BudgetModel {
        BudgetModel(readyToAssign: 0, groups: groups, uncategorized: 0, uncategorizedCredit: 0, needsCategory: waiting, shortfalls: short, futureAssigned: future,
                    futureReadyToAssign: ahead, widestAssigned: "", widestAvailable: "", widestAssignedTotal: "", widestAvailableTotal: "")
    }

    func testTheRowsComeInTheOrderTheyMatter() {
        let months: [(month: String, amount: Int64)] = [("2027-01", 100), ("2027-02", 200), ("2027-03", 300), ("2027-04", 400)]
        let needs = BudgetNeed.list(model([GroupModel(name: "Everyday", rows: [row("dining", -6_800), row("food", 5_000), row("fun", -1_200)])],
                                          waiting: Uncategorized.Counts(total: 2, amount: 3_100, day: "2026-12-28"), short: months), showHidden: false, cash: "Cash runs short.")
        XCTAssertEqual(needs.map(\.id), ["overspent", "categorize", "short:2027-01", "short:2027-02", "short:2027-03", "cash"], "Three later months at most")
        XCTAssertEqual(needs[0].kind, .overspent(count: 2, amount: 8_000))
        XCTAssertEqual(needs[1].kind, .categorize(count: 2, amount: 3_100, day: "2026-12-28"))
        XCTAssertEqual(needs[5].title("USD"), "Cash runs short.")
        XCTAssertNil(needs[5].detail("USD"))
        XCTAssertTrue(BudgetNeed.list(model([GroupModel(name: "Everyday", rows: [row("food", 5_000)])]), showHidden: false).isEmpty, "Nothing to say, no card")
    }

    /// Spending an import left in its own "Uncategorized" asks for a category; it isn't overspending as well.
    func testAnImportsUncategorizedIsSaidOnce() {
        let groups = [GroupModel(name: "Everyday", rows: [row("imported", -900, name: "Uncategorized"), row("local-uncategorized", -500, name: "Other")])]
        XCTAssertEqual(BudgetNeed.list(model(groups, waiting: Uncategorized.Counts(total: 1, amount: 1_400, day: "2026-12-28")), showHidden: false).map(\.id), ["categorize"])
    }

    func testHiddenCategoriesCountOnlyWhileTheyShow() {
        let groups = [GroupModel(name: "Everyday", rows: [row("dining", -100)]), GroupModel(name: HiddenGroup, rows: [row("old", -50, hidden: true)])]
        XCTAssertEqual(BudgetNeed.list(model(groups), showHidden: false).first?.kind, .overspent(count: 1, amount: 100))
        XCTAssertEqual(BudgetNeed.list(model(groups), showHidden: true).first?.kind, .overspent(count: 2, amount: 150))
    }

    func testATipThatSaysTheSameGivesWay() {
        let over = BudgetNeed(kind: .overspent(count: 1, amount: 1)), short = BudgetNeed(kind: .short(month: "2027-01", amount: 1))
        XCTAssertEqual(BudgetNeed.covers([], later: false), [])
        XCTAssertEqual(BudgetNeed.covers([over, short], later: false), ["overspent", "overspendCarried", "cardOverspent"])
        XCTAssertEqual(BudgetNeed.covers([BudgetNeed(kind: .categorize(count: 1, amount: 1, day: ""))], later: true), ["toCategorize", "ahead"])
    }

    func testWhatLaterMonthsHave() {
        XCTAssertNil(model([]).laterNote("USD"))
        XCTAssertEqual(model([], future: 185_500).laterNote("USD"), "$1,855.00 is set aside for later months")
        // More assigned than there is isn't set aside for anything.
        XCTAssertEqual(model([], future: 185_500, ahead: -200_000).laterNote("USD"), "Assigned to future months: $1,855.00.")
        // A month that's short has a row of its own.
        XCTAssertNil(model([], short: [("2027-01", 100)], future: 185_500).laterNote("USD"))
    }
}
