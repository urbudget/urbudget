import XCTest
@testable import UrBudget

/// Brief 07: how the Forecast counts a target (F11), and Underfunded kept to the money there is
/// (F08), as the iPhone's editors and Quick assign use them.
@MainActor
final class FundingTests: XCTestCase {
    private func settled(_ store: BudgetStore) async { await withCheckedContinuation { done in store.afterPending { done.resume() } } }

    /// The engine's read for a monthly target in "Savings": Automatic counts it as set aside.
    private let read: JSON = [
        "categoryId": "trip", "eligible": true, "automatic": "setAside", "automaticReason": "savingsGroup", "stale": false, "offer": true,
        "everyday": 0, "options": [
            ["treatment": "automatic", "suggested": 0, "delta": 0],
            ["treatment": "everyday", "suggested": 50_000, "delta": 50_000],
            ["treatment": "setAside", "suggested": 0, "delta": 0],
        ],
    ]

    func testWhatASaveDoesToTheTreatment() {
        XCTAssertNil(forecastTreatmentToSave(nil, choice: "everyday"))
        XCTAssertNil(forecastTreatmentToSave(read, choice: "automatic"))
        XCTAssertEqual(forecastTreatmentToSave(read, choice: "everyday"), "everyday")
        var saved = read
        saved["saved"] = "everyday"
        XCTAssertNil(forecastTreatmentToSave(saved, choice: "everyday"))
        XCTAssertEqual(forecastTreatmentToSave(saved, choice: "automatic"), "automatic")
        // A target of another kind: the choice goes with the old target, whatever is picked.
        var stale = saved
        stale["stale"] = true
        stale["offer"] = false
        XCTAssertEqual(forecastTreatmentToSave(stale, choice: "everyday"), "automatic")
        // A repeating schedule counts instead: no new choice, but Reset works.
        var dormant = read
        dormant["offer"] = false
        dormant["saved"] = "setAside"
        dormant["suppressed"] = "schedule"
        XCTAssertNil(forecastTreatmentToSave(dormant, choice: "everyday"))
        XCTAssertNil(forecastTreatmentToSave(dormant, choice: "setAside"))
        XCTAssertEqual(forecastTreatmentToSave(dormant, choice: "automatic"), "automatic")
    }

    func testTheExplanationFollowsTheEngine() {
        XCTAssertEqual(forecastTreatmentHelp(read, choice: "automatic", currency: "USD"),
                       "Automatic counts it as money set aside, because its group is named for saving.")
        XCTAssertTrue(forecastTreatmentHelp(read, choice: "everyday", currency: "USD")
            .hasSuffix("Suggested everyday spending becomes \(money(50_000, "USD")) a month."))
        var history = read
        history["supersededBy"] = "history"
        XCTAssertTrue(forecastTreatmentHelp(history, choice: "everyday", currency: "USD").contains("so this choice doesn't change it"))
        var dormant = read
        dormant["saved"] = "everyday"
        dormant["suppressed"] = "hidden"
        XCTAssertEqual(forecastTreatmentHelp(dormant, choice: "everyday", currency: "USD"),
                       "Kept as Everyday spending, but not used now: the Forecast leaves out hidden categories.")
    }

    func testAGroupsLimitIsRememberedPerBudgetOnlyWhenAsked() throws {
        let defaults = try XCTUnwrap(UserDefaults(suiteName: "FundingTests"))
        defaults.removePersistentDomain(forName: "FundingTests")
        XCTAssertNil(QuickAssignLimit.remembered("a", in: defaults))
        QuickAssignLimit.remember(false, for: "a", in: defaults)
        XCTAssertEqual(QuickAssignLimit.remembered("a", in: defaults), false)
        XCTAssertNil(QuickAssignLimit.remembered("b", in: defaults), "Another budget keeps its own")
        XCTAssertNil(QuickAssignLimit.remembered(nil, in: defaults))
        QuickAssignLimit.remember(nil, for: "a", in: defaults)
        XCTAssertNil(QuickAssignLimit.remembered("a", in: defaults), "Reset forgets it")

        // The limit and the changes shown go into the action; nothing else does.
        let params = quickAssignParams(["categories": []], month: "2026-12", mode: "underfunded", categories: ["rent"], limit: false)
        let expecting = QuickAssignLimit.expecting(params, changes: [["id": "rent", "before": 0, "after": 50_000]])
        XCTAssertEqual(expecting["action"]["limitToAvailable"], false)
        XCTAssertEqual(expecting["action"]["expectedChanges"], [["id": "rent", "after": 50_000]])
        XCTAssertEqual(expecting["action"]["categories"], ["rent"])
    }

    func testATargetAndItsTreatmentSaveAsOneChange() async throws {
        let repository = try await TestLibrary.repository()
        let store = BudgetStore(repository: repository)
        store.createBudget(name: "Forecast treatment", currency: "USD", sample: true)
        await settled(store)
        let groceries = try XCTUnwrap(store.budget?.rows("categories").first { $0.text("name") == "Groceries" }).text("id")
        let goal: JSON = ["goal_type": "NEED", "goal_cadence": 1, "goal_cadence_frequency": 1, "goal_needs_whole_amount": true,
                          "goal_target": 4_000_000, "goal_creation_month": .string("\(Dates.currentMonth)-01")]
        let draft: JSON = ["target": 400_000, "goal": goal]
        let before = try await store.query("forecastTreatment", ["categoryId": .string(groceries), "today": .string(Dates.today), "draft": draft])
        XCTAssertTrue(before.flag("eligible"))
        XCTAssertTrue(before.flag("offer"))
        XCTAssertEqual(before.rows("options").map { $0.text("treatment") }, ["automatic", "everyday", "setAside"])

        let target = try XCTUnwrap(store.budget?.row("categories", id: groceries)).long("target")
        try await store.saveTarget(category: groceries, goal: goal, amount: 400_000, treatment: "setAside")
        var saved = try XCTUnwrap(store.budget?.row("categories", id: groceries))
        XCTAssertEqual(saved.long("target"), 400_000)
        XCTAssertEqual(saved.text("forecastTreatment"), "setAside")
        // One Undo takes both back.
        store.undo()
        await settled(store)
        saved = try XCTUnwrap(store.budget?.row("categories", id: groceries))
        XCTAssertEqual(saved.long("target"), target)
        XCTAssertEqual(saved.text("forecastTreatment"), "")
        XCTAssertNil(store.error)
    }

    func testUnderfundedKeptToTheMoneyThereIsAndRefusedOnceTheBudgetChanged() async throws {
        let repository = try await TestLibrary.repository()
        let store = BudgetStore(repository: repository)
        store.createBudget(name: "Only available", currency: "USD", sample: true)
        await settled(store)
        let rent = try XCTUnwrap(store.budget?.rows("categories").first { $0.text("name") == "Groceries" }).text("id")
        // It needs far more than Unassigned holds.
        try await store.saveTarget(category: rent, goal: ["goal_type": "NEED", "goal_cadence": 1, "goal_cadence_frequency": 1,
                                                          "goal_needs_whole_amount": true, "goal_target": 1_000_000_000,
                                                          "goal_creation_month": .string("\(Dates.currentMonth)-01")],
                                   amount: 100_000_000)
        let month = store.month
        let limited = try await store.query("underfundedPreview", QuickAssignLimit.previewParams(month: month, categories: [rent], limit: true))
        let whole = try await store.query("underfundedPreview", QuickAssignLimit.previewParams(month: month, categories: [rent], limit: false))
        XCTAssertGreaterThan(limited.long("remainingNeed"), 0)
        XCTAssertGreaterThanOrEqual(limited.long("unassignedAfter"), min(0, limited.long("unassignedBefore")), "Limited, it never makes Unassigned worse than nothing")
        XCTAssertLessThanOrEqual(limited.long("assigned"), max(0, limited.long("capacity")))
        XCTAssertEqual(whole.long("remainingNeed"), 0)
        XCTAssertLessThan(whole.long("unassignedAfter"), 0)
        XCTAssertLessThan(limited.long("assigned"), whole.long("assigned"))

        // Applied with what another preview showed: refused, and nothing changes.
        let budget = try XCTUnwrap(store.budget)
        let params = quickAssignParams(budget, month: month, mode: "underfunded", categories: [rent], limit: true)
        let revision = store.revision
        do {
            try await store.committing("workflow", QuickAssignLimit.expecting(params, changes: whole.rows("changes")))
            XCTFail("A preview of other changes must be refused")
        } catch {}
        XCTAssertEqual(store.revision, revision)
        try await store.committing("workflow", QuickAssignLimit.expecting(params, changes: limited.rows("changes")))
        if let change = limited.rows("changes").first {
            XCTAssertEqual(store.summary?.rows("categories").first { $0.text("id") == rent }?.long("assigned"), change.long("after"))
        }
        XCTAssertNil(store.error)
    }
}
