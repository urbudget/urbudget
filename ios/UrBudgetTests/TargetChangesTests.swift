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
            ["from": "2027-06", "target": 100, "goal": "monthly"],
            ["from": "2027-08", "target": 1_000_000_000_001, "goal": goal],
            // A plain amount each month has no goal.
            ["from": "2027-05", "target": 160_000],
            Self.change("2027-01", 165_000), Self.change("2027-07", 999),
            // A malformed entry is as if it weren't there: February's valid one is read.
            Self.change("2027-02", 155_000),
            // A goal without a kind reads as a monthly savings builder, as a category's own does.
            ["from": "2027-09", "target": 20_000, "goal": ["goal_creation_month": "2027-09-01"]],
        ]
        XCTAssertEqual(TargetChanges.list(category).map(\.from), ["2027-01", "2027-02", "2027-05", "2027-07", "2027-09"])
        XCTAssertEqual(TargetChanges.list(category).map(\.target), [165_000, 155_000, 160_000, 170_000, 20_000], "a month listed twice keeps its first")
        XCTAssertTrue(TargetChanges.list(category)[2].goal.isNull)
        XCTAssertEqual(TargetChanges.list(category)[2].fields, ["target": 160_000])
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
        // A card payment category's target, whatever its kind.
        var card = rent
        card["paymentAccountId"] = "visa"
        card["goal"] = ["goal_type": "DEBT", "goal_target": 500_000]
        XCTAssertTrue(TargetChanges.list(card).isEmpty)
        card["goal"] = Self.goal(50_000, from: "2026-06")
        XCTAssertFalse(TargetChanges.ordinary(card))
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
        // A plain amount each month comes with no goal: the month has none.
        let plain: JSON = ["id": "rent", "targetChange": ["from": "2027-03", "target": 160_000]]
        XCTAssertFalse(TargetChanges.forMonth(rent, row: plain).has("goal"))
        XCTAssertEqual(targetDescription(TargetChanges.forMonth(rent, row: plain)), String(localized: "Set aside"))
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

        // In the engine's words where the engine refuses it too: this month, or the target's start.
        let thisMonth = String(localized: "A change can only start after this month.")
        XCTAssertEqual(TargetChanges.refusal("2026-12", category: one, month: "2026-12", current: "2026-12"), thisMonth)
        XCTAssertEqual(TargetChanges.refusal("2026-11", category: one, month: "2026-10", current: "2026-12"), thisMonth)
        XCTAssertEqual(TargetChanges.refusal("", category: one, month: "2026-12", current: "2026-12"), thisMonth)
        XCTAssertNil(TargetChanges.refusal("2027-01", category: one, month: "2026-12", current: "2026-12"))
        let starts = String(localized: "A change can only start after the month its target starts.")
        XCTAssertEqual(TargetChanges.refusal("2027-03", category: later, month: "2026-12", current: "2026-12"), starts)
        XCTAssertEqual(TargetChanges.refusal("2026-12", category: later, month: "2027-01", current: "2026-12"), starts)
        // Opened on a month ahead, a new change starts after it.
        XCTAssertEqual(TargetChanges.refusal("2027-03", category: one, month: "2027-03", current: "2026-12"),
                       String(localized: "Choose a month after \(Dates.monthLabel("2027-03"))."))
        XCTAssertEqual(TargetChanges.refusal("2026-12", category: one, month: "2027-03", current: "2026-12"),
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

/// Against the engine: the shared fixture (shared/fixtures/target-changes.json) read through the
/// app's model, and adding, editing and removing changes as the editor saves them.
@MainActor
final class TargetChangesEngineTests: XCTestCase {
    private func settled(_ store: BudgetStore) async { await withCheckedContinuation { done in store.afterPending { done.resume() } } }

    private static let fixture: JSON = {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .appendingPathComponent("../../shared/fixtures/target-changes.json")
        return (try? JSON.parse(Data(contentsOf: url))) ?? [:]
    }()

    /// Each case, each month: the month row's target as the app reads it (its `targetChange`, or
    /// the category's own), what it needs and its indicator through `CategoryStatus`, and the
    /// app's own reading of the list, which the editor shows, agreeing with the engine's.
    func testTheSharedFixtureThroughTheAppsModel() throws {
        let fixture = Self.fixture
        let cases = fixture["cases"].array
        XCTAssertEqual(cases.count, 9, "shared/fixtures/target-changes.json")
        for item in cases {
            let name = item.text("name"), id = item.text("categoryId")
            // As of 18 December 2026, as the engine's own replay reads it.
            var budget = item["budget"]
            budget["calculationAsOfMonth"] = fixture["asOfMonth"]
            budget["calculationAsOfDate"] = fixture["today"]
            let category = try XCTUnwrap(budget.row("categories", id: id), name)
            for (month, expected) in item["expected"].object.sorted(by: { $0.key < $1.key }) {
                let summary = try NativeCore.engine("calculate", budget: budget, params: ["month": .string(month)])
                let row = try XCTUnwrap(summary.rows("categories").first { $0.text("id") == id }, "\(name) \(month)")
                let at = "\(name) \(month)"
                let version = TargetChanges.inEffect(category, row: row)
                XCTAssertEqual(version.target, expected.long("target"), at)
                XCTAssertEqual(version.from, expected["from"].isNull ? nil : expected.text("from"), at)
                XCTAssertEqual(TargetChanges.forMonth(category, row: row).long("target"), expected.long("target"), at)
                XCTAssertEqual(EffectiveTarget.amount(category: category, summary: row), expected.long("target"), at)
                let state = CategoryStatus(category: category, summary: row, month: month)
                XCTAssertEqual(state.needed, expected.long("needed"), at)
                XCTAssertEqual(state.indicator, expected.text("indicator"), at)
                XCTAssertEqual(row.long("targetFundingFunded"), expected.long("funded"), at)
                // The list the editor reads gives the same version as the engine's month row.
                let mine = TargetChanges.version(category, month: month)
                XCTAssertEqual(mine.from, version.from, "\(at): the app's reading of the list")
                XCTAssertEqual(mine.target, version.target, "\(at): the app's reading of the list")
            }
        }
    }

    private func store(_ name: String) async throws -> (BudgetStore, String) {
        let store = BudgetStore(repository: try await TestLibrary.repository())
        store.createBudget(name: name, currency: "USD", sample: true)
        await settled(store)
        let groceries = try XCTUnwrap(store.budget?.rows("categories").first { $0.text("name") == "Groceries" }).text("id")
        try await store.saveTarget(category: groceries, goal: monthly(40_000, from: Dates.addMonths(Dates.currentMonth, -2)), amount: 40_000)
        return (store, groceries)
    }

    private func monthly(_ target: Int64, from month: String) -> JSON {
        ["goal_type": "NEED", "goal_cadence": 1, "goal_cadence_frequency": 1, "goal_needs_whole_amount": true,
         "goal_target": .int(target * 10), "goal_creation_month": .string("\(month)-01")]
    }

    private func row(_ store: BudgetStore, _ id: String) -> JSON? {
        store.summary?.rows("categories").first { $0.text("id") == id }
    }

    func testAddingAChangeAndRemovingItWithUndo() async throws {
        let (store, id) = try await store("Target change added")
        let next = Dates.addMonths(Dates.currentMonth, 1)
        // Saved as the new-change page saves it.
        try await store.saveTargetChange(category: id, from: next, target: 45_000, goal: monthly(45_000, from: next))
        var category = try XCTUnwrap(store.budget?.row("categories", id: id))
        XCTAssertEqual(category.long("target"), 40_000, "the target itself stays")
        XCTAssertEqual(TargetChanges.list(category).map(\.from), [next])
        XCTAssertEqual(TargetChanges.list(category).first?.target, 45_000)
        XCTAssertEqual(TargetChanges.list(category).first?.goal.text("goal_creation_month"), "\(next)-01")
        XCTAssertEqual(TargetChanges.ahead(category, after: store.month).count, 1)
        // This month keeps the target it had; the next has the change.
        XCTAssertNil(TargetChanges.inEffect(category, row: row(store, id)).from)
        store.selectMonth(next)
        await settled(store)
        XCTAssertEqual(TargetChanges.inEffect(category, row: row(store, id)).from, next)
        XCTAssertEqual(EffectiveTarget.amount(category: category, summary: row(store, id)), 45_000)
        // An earlier month is refused, by the app and by the engine.
        XCTAssertNotNil(TargetChanges.refusal(Dates.currentMonth, category: category, month: Dates.currentMonth, current: Dates.currentMonth))
        do {
            try await store.saveTargetChange(category: id, from: Dates.currentMonth, target: 50_000, goal: monthly(50_000, from: Dates.currentMonth))
            XCTFail("A new change this month must be refused")
        } catch {}
        // Undo takes the change back; removing it leaves no list.
        store.undo()
        await settled(store)
        category = try XCTUnwrap(store.budget?.row("categories", id: id))
        XCTAssertFalse(category.has("targetChanges"))
        store.redo()
        await settled(store)
        try await store.removeTargetChange(category: id, from: next)
        category = try XCTUnwrap(store.budget?.row("categories", id: id))
        XCTAssertFalse(category.has("targetChanges"), "the last one takes the key with it")
        XCTAssertEqual(category.long("target"), 40_000)
        XCTAssertNil(store.error)
    }

    /// A change whose month has come, edited in that month: the change in effect is replaced, and
    /// the target before it and the months before it keep theirs.
    func testEditingTheChangeInEffectInItsMonth() async throws {
        let (store, id) = try await store("Target change edited in its month")
        let now = Dates.currentMonth, later = Dates.addMonths(now, 3)
        // Made in an earlier month (the engine takes a new one only after this month).
        let changes: JSON = [["from": .string(now), "target": 42_000, "goal": monthly(42_000, from: now)],
                             ["from": .string(later), "target": 48_000, "goal": monthly(48_000, from: later)]]
        try await store.editing { budget in
            var rows = budget["categories"].array
            guard let index = rows.firstIndex(where: { $0.text("id") == id }) else { return }
            rows[index]["targetChanges"] = changes
            budget["categories"] = .array(rows)
        }
        var category = try XCTUnwrap(store.budget?.row("categories", id: id))
        let shown = TargetChanges.inEffect(category, row: row(store, id))
        XCTAssertEqual(shown.from, now, "the editor opens on the change in effect")
        XCTAssertEqual(shown.target, 42_000)
        XCTAssertEqual(TargetChanges.ahead(category, after: now).map(\.from), [later])
        // Snoozed this month, as the editor's toggle saves it on the change.
        var goal = monthly(44_000, from: now)
        goal["goal_snoozed_at"] = .string("\(now)-01")
        try await store.saveTargetChange(category: id, from: now, target: 44_000, goal: goal)
        category = try XCTUnwrap(store.budget?.row("categories", id: id))
        XCTAssertEqual(category.long("target"), 40_000, "the target before it stays")
        XCTAssertEqual(TargetChanges.list(category).map(\.target), [44_000, 48_000])
        XCTAssertEqual(EffectiveTarget.amount(category: category, summary: row(store, id)), 44_000)
        XCTAssertTrue(CategoryStatus(category: category, summary: row(store, id), month: now).snoozed)
        // The month before keeps the target it had.
        store.selectMonth(Dates.addMonths(now, -1))
        await settled(store)
        XCTAssertNil(TargetChanges.inEffect(category, row: row(store, id)).from)
        XCTAssertEqual(EffectiveTarget.amount(category: category, summary: row(store, id)), 40_000)
        // Remove this change: the target before it carries on in its month.
        store.selectMonth(now)
        await settled(store)
        try await store.removeTargetChange(category: id, from: now)
        category = try XCTUnwrap(store.budget?.row("categories", id: id))
        XCTAssertNil(TargetChanges.inEffect(category, row: row(store, id)).from)
        XCTAssertEqual(TargetChanges.list(category).map(\.from), [later])
        XCTAssertNil(store.error)
    }
}
