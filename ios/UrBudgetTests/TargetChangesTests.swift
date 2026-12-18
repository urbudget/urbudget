import XCTest
@testable import UrBudget

/// Request 59, a target that changes from a later month (target-changes.md), as the iPhone and
/// iPad read it: the list a category keeps, the version in effect in a month, a month row's
/// `targetChange` through the statuses, where a new change can start, and the actions the editor
/// sends.
final class TargetChangesTests: XCTestCase {
    /// Rent: 1,500.00 each month from June 2026; 1,650.00 from January 2027; 1,700.00 from July.
    private static func goal(_ target: Int64, from month: String, type: String = "NEED") -> JSON {
        ["goal_type": .string(type), "goal_cadence": 1, "goal_cadence_frequency": 1, "goal_needs_whole_amount": true,
         "goal_target": .int(target * 10), "goal_creation_month": .string("\(month)-01")]
    }
    private static func change(_ from: String, _ target: Int64) -> JSON {
        ["from": .string(from), "target": .int(target), "goal": goal(target, from: from)]
    }
    private let rent: JSON = ["id": "rent", "name": "Rent", "group": "Bills", "target": 150_000, "goal": goal(150_000, from: "2026-06"),
                              "targetChanges": [change("2027-07", 170_000), change("2027-01", 165_000)]]

    func testTheListIsInOrderAndLeavesOutWhatIsMalformedOneByOne() {
        var category = rent
        let goal = Self.goal(100, from: "2027-02")
        category["targetChanges"] = [
            Self.change("2027-07", 170_000), "not a change",
            ["from": "2027-13", "target": 100, "goal": goal],
            ["from": "2027-02", "target": -5, "goal": goal],
            ["from": "2027-03", "target": 100, "goal": ["goal_type": "LOAN"]],
            ["from": "2027-04", "target": "lots", "goal": goal],
            ["from": "2027-05", "target": 100],
            Self.change("2027-01", 165_000), Self.change("2027-07", 999),
        ]
        XCTAssertEqual(TargetChanges.list(category).map(\.from), ["2027-01", "2027-07"])
        XCTAssertEqual(TargetChanges.list(category).map(\.target), [165_000, 170_000], "a month listed twice keeps its first")
        XCTAssertTrue(TargetChanges.list(["id": "x", "target": 100]).isEmpty, "none listed")
    }

    func testChangesAreLeftOutWholeWithoutAnOrdinaryTarget() {
        var none = rent
        none.remove("goal")
        none["target"] = 0
        XCTAssertTrue(TargetChanges.list(none).isEmpty)
        var loan = rent
        loan["goal"] = ["goal_type": "LOAN", "loanAccountIds": ["car"]]
        loan["target"] = 0
        XCTAssertFalse(TargetChanges.ordinary(loan))
        XCTAssertTrue(TargetChanges.list(loan).isEmpty)
        var card = rent
        card["paymentAccountId"] = "visa"
        card["goal"] = ["goal_type": "DEBT", "goal_target": 500_000]
        XCTAssertTrue(TargetChanges.list(card).isEmpty)
        // An amount with no goal is an ordinary target (Set aside each month).
        var plain = rent
        plain.remove("goal")
        XCTAssertEqual(TargetChanges.list(plain).count, 2)
    }

    func testTheVersionInEffectInEachMonthAndTheChangesAhead() {
        XCTAssertEqual(TargetChanges.version(rent, month: "2026-12"), TargetChanges.base(rent))
        XCTAssertEqual(TargetChanges.version(rent, month: "2026-12").target, 150_000)
        XCTAssertEqual(TargetChanges.version(rent, month: "2027-01").from, "2027-01")
        XCTAssertEqual(TargetChanges.version(rent, month: "2027-06").target, 165_000)
        XCTAssertEqual(TargetChanges.version(rent, month: "2027-07").target, 170_000)
        XCTAssertEqual(TargetChanges.version(rent, month: "2030-01").target, 170_000)
        XCTAssertEqual(TargetChanges.ahead(rent, after: "2026-12").map(\.from), ["2027-01", "2027-07"])
        XCTAssertEqual(TargetChanges.ahead(rent, after: "2027-01").map(\.from), ["2027-07"])
        XCTAssertTrue(TargetChanges.ahead(rent, after: "2027-07").isEmpty)
        // A change ahead's line reads as a target's.
        XCTAssertEqual(targetDescription(TargetChanges.ahead(rent, after: "2026-12")[0].fields), String(localized: "Set aside each month"))
    }

    func testAMonthRowsChangeIsTheTargetThatMonthShows() {
        // The engine's row for January has its change.
        let january: JSON = ["id": "rent", "assigned": 150_000, "available": 150_000, "needed": 15_000, "targetChange": Self.change("2027-01", 165_000)]
        let shown = TargetChanges.forMonth(rent, row: january)
        XCTAssertEqual(shown.long("target"), 165_000)
        XCTAssertEqual(shown["goal"].long("goal_target"), 1_650_000)
        XCTAssertEqual(shown["targetChanges"], rent["targetChanges"], "only the target and goal are the month's")
        XCTAssertEqual(TargetChanges.inEffect(rent, row: january).from, "2027-01")
        XCTAssertEqual(EffectiveTarget.amount(category: rent, summary: january), 165_000)
        XCTAssertEqual(CategoryStatus(category: rent, summary: january, month: "2027-01").needed, 15_000)
        // December's has none: the base.
        let december: JSON = ["id": "rent", "assigned": 150_000, "available": 150_000, "needed": 0]
        XCTAssertNil(TargetChanges.inEffect(rent, row: december).from)
        XCTAssertEqual(TargetChanges.forMonth(rent, row: december), rent)
        XCTAssertEqual(EffectiveTarget.amount(category: rent, summary: december), 150_000)
        // Overfunded against the month's own target: 1,600.00 is more than December's 1,500.00,
        // not January's 1,650.00 (Reduce overfunding's filter).
        var decemberMore = december
        decemberMore["available"] = 160_000
        XCTAssertTrue(EffectiveTarget.overfunded(category: rent, summary: decemberMore))
        var januaryMore = january
        januaryMore["available"] = 160_000
        XCTAssertFalse(EffectiveTarget.overfunded(category: rent, summary: januaryMore))
    }

    func testAChangeSnoozedInItsMonthAndOneToABalanceAreReadAsTheMonthHasThem() {
        // Snoozed in its own month: it asks for nothing then.
        var snoozed = Self.change("2027-01", 165_000)
        snoozed["goal"]["goal_snoozed_at"] = "2027-01-01"
        let row: JSON = ["id": "rent", "assigned": 0, "available": 0, "needed": 0, "targetChange": snoozed]
        XCTAssertTrue(EffectiveTarget.snoozed(category: rent, summary: row, month: "2027-01"))
        let state = CategoryStatus(category: rent, summary: row, month: "2027-01")
        XCTAssertTrue(state.snoozed)
        XCTAssertEqual(state.indicator, "snoozed")
        // The base's snooze isn't the change's month's.
        var base = rent
        base["goal"]["goal_snoozed_at"] = "2027-01-01"
        let awake: JSON = ["id": "rent", "assigned": 0, "available": 0, "targetChange": Self.change("2027-01", 165_000)]
        XCTAssertFalse(EffectiveTarget.snoozed(category: base, summary: awake, month: "2027-01"))
        XCTAssertEqual(CategoryStatus(category: base, summary: awake, month: "2027-01").needed, 165_000)

        // Changed to a balance to keep: it asks for nothing this month, and the rest is needed eventually.
        let balance: JSON = ["from": "2027-02", "target": 500_000, "goal": ["goal_type": "TB", "goal_target": 5_000_000]]
        let february: JSON = ["id": "rent", "assigned": 0, "available": 100_000, "targetChange": balance, "targetProgress": 20,
                              "targetFundingRequired": 500_000, "targetFundingFunded": 100_000]
        let kept = CategoryStatus(category: rent, summary: february, month: "2027-02")
        XCTAssertEqual(kept.needed, 0)
        XCTAssertEqual(kept.eventually, 400_000)
        var monthly = february
        monthly.remove("targetChange")
        XCTAssertEqual(CategoryStatus(category: rent, summary: monthly, month: "2027-02").eventually, 0, "the base is a monthly target")
    }

    /// The From month: after the month shown, the current month and the target's start, and not
    /// one that already has a change; an earlier one is refused in plain words.
    func testWhereANewChangeCanStart() {
        XCTAssertEqual(TargetChanges.defaultFrom(rent, month: "2026-12", current: "2026-12"), "2027-02", "January has a change already")
        var one = rent
        one["targetChanges"] = [Self.change("2027-07", 170_000)]
        XCTAssertEqual(TargetChanges.defaultFrom(one, month: "2026-12", current: "2026-12"), "2027-01")
        XCTAssertEqual(TargetChanges.defaultFrom(one, month: "2027-03", current: "2026-12"), "2027-04", "after a month ahead shown")
        XCTAssertEqual(TargetChanges.defaultFrom(one, month: "2026-10", current: "2026-12"), "2027-01", "after this month, for a month past")
        var later = one
        later["goal"]["goal_creation_month"] = "2027-03-01"
        XCTAssertEqual(TargetChanges.defaultFrom(later, month: "2026-12", current: "2026-12"), "2027-04", "after the target's start")

        let december = String(localized: "Choose a month after \(Dates.monthLabel("2026-12")).")
        XCTAssertEqual(TargetChanges.refusal("2026-12", category: one, month: "2026-12", current: "2026-12"), december)
        XCTAssertEqual(TargetChanges.refusal("2026-11", category: one, month: "2026-10", current: "2026-12"), december)
        XCTAssertEqual(TargetChanges.refusal("", category: one, month: "2026-12", current: "2026-12"), december)
        XCTAssertNil(TargetChanges.refusal("2027-01", category: one, month: "2026-12", current: "2026-12"))
        XCTAssertEqual(TargetChanges.refusal("2027-03", category: one, month: "2027-03", current: "2026-12"),
                       String(localized: "Choose a month after \(Dates.monthLabel("2027-03"))."))
        XCTAssertEqual(TargetChanges.refusal("2027-03", category: later, month: "2026-12", current: "2026-12"),
                       String(localized: "Choose a month after \(Dates.monthLabel("2027-03"))."))
        XCTAssertEqual(TargetChanges.refusal("2027-07", category: one, month: "2026-12", current: "2026-12"),
                       String(localized: "The target already changes from \(Dates.monthLabel("2027-07")). Open that change under Changes ahead to edit it."))
    }

    func testTheActionsTheEditorSends() {
        let goal = Self.goal(165_000, from: "2027-01")
        XCTAssertEqual(TargetChanges.setAction(category: "rent", from: "2027-01", target: 165_000, goal: goal),
                       ["type": "setTargetChange", "categoryId": "rent", "from": "2027-01", "target": 165_000, "goal": goal])
        XCTAssertEqual(TargetChanges.removeAction(category: "rent", from: "2027-01"),
                       ["type": "removeTargetChange", "categoryId": "rent", "from": "2027-01"])
    }
}

/// The same through the app's store: what an edit of the category's own target does to its
/// changes (an older app's round trip, and removing the target).
@MainActor
final class TargetChangesStoreTests: XCTestCase {
    private func settled(_ store: BudgetStore) async { await withCheckedContinuation { done in store.afterPending { done.resume() } } }

    private func store(_ name: String) async throws -> (BudgetStore, String) {
        let store = BudgetStore(repository: try await TestLibrary.repository())
        store.createBudget(name: name, currency: "USD", sample: true)
        await settled(store)
        let groceries = try XCTUnwrap(store.budget?.rows("categories").first { $0.text("name") == "Groceries" }).text("id")
        return (store, groceries)
    }

    private func monthly(_ target: Int64, from month: String) -> JSON {
        ["goal_type": "NEED", "goal_cadence": 1, "goal_cadence_frequency": 1, "goal_needs_whole_amount": true,
         "goal_target": .int(target * 10), "goal_creation_month": .string("\(month)-01")]
    }

    /// Changes written as a newer app would, beside an ordinary target.
    private func withChanges(_ store: BudgetStore, _ id: String) async throws -> JSON {
        let next = Dates.addMonths(Dates.currentMonth, 1), later = Dates.addMonths(Dates.currentMonth, 6)
        try await store.saveTarget(category: id, goal: monthly(40_000, from: Dates.currentMonth), amount: 40_000)
        let changes: JSON = [["from": .string(next), "target": 45_000, "goal": monthly(45_000, from: next)],
                             ["from": .string(later), "target": 50_000, "goal": monthly(50_000, from: later)]]
        try await store.editing { budget in
            var rows = budget["categories"].array
            guard let index = rows.firstIndex(where: { $0.text("id") == id }) else { return }
            rows[index]["targetChanges"] = changes
            budget["categories"] = .array(rows)
        }
        XCTAssertEqual(store.budget?.row("categories", id: id)?["targetChanges"], changes)
        return changes
    }

    func testEditingTheTargetItselfKeepsItsChanges() async throws {
        let (store, id) = try await store("Target changes kept")
        let changes = try await withChanges(store, id)
        try await store.saveTarget(category: id, goal: monthly(42_000, from: Dates.currentMonth), amount: 42_000, treatment: nil)
        let saved = try XCTUnwrap(store.budget?.row("categories", id: id))
        XCTAssertEqual(saved.long("target"), 42_000)
        XCTAssertEqual(saved["targetChanges"], changes)
        XCTAssertNil(store.error)
    }

    func testRemovingTheTargetRemovesItsChangesAndUndoBringsThemBack() async throws {
        let (store, id) = try await store("Target changes removed")
        let changes = try await withChanges(store, id)
        try await store.saveTarget(category: id, goal: nil, amount: 0)
        var saved = try XCTUnwrap(store.budget?.row("categories", id: id))
        XCTAssertEqual(saved.long("target"), 0)
        XCTAssertFalse(saved.has("goal"))
        XCTAssertFalse(saved.has("targetChanges"))
        store.undo()
        await settled(store)
        saved = try XCTUnwrap(store.budget?.row("categories", id: id))
        XCTAssertEqual(saved.long("target"), 40_000)
        XCTAssertEqual(saved["targetChanges"], changes)
        XCTAssertNil(store.error)
    }

    /// An older app removes the target and leaves its changes, which the engine then ignores. A
    /// target made again here starts with none: the old ones don't come back.
    func testATargetMadeAgainAfterAnOlderAppRemovedOneStartsWithoutItsChanges() async throws {
        let (store, id) = try await store("Target changes left by an older app")
        _ = try await withChanges(store, id)
        try await store.editing { budget in
            var rows = budget["categories"].array
            guard let index = rows.firstIndex(where: { $0.text("id") == id }) else { return }
            rows[index].remove("goal")
            rows[index]["target"] = 0
            budget["categories"] = .array(rows)
        }
        var saved = try XCTUnwrap(store.budget?.row("categories", id: id))
        XCTAssertTrue(saved.has("targetChanges"))
        XCTAssertTrue(TargetChanges.list(saved).isEmpty, "ignored without a target")
        try await store.saveTarget(category: id, goal: monthly(30_000, from: Dates.currentMonth), amount: 30_000)
        saved = try XCTUnwrap(store.budget?.row("categories", id: id))
        XCTAssertEqual(saved.long("target"), 30_000)
        XCTAssertFalse(saved.has("targetChanges"))
        XCTAssertNil(store.error)
    }
}
