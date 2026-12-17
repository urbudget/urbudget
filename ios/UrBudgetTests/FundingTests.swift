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
        // A planned loan pays from the category: its payment is the Forecast's one outflow there.
        dormant["suppressed"] = "loan"
        XCTAssertEqual(forecastTreatmentHelp(dormant, choice: "everyday", currency: "USD"),
                       "Kept as Everyday spending, but not used now: a loan's payoff plan pays from this category and already counts in the Forecast.")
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

/// Brief 07 wave 2 on the engine's own output, which the desktop and Android read too
/// (shared/fixtures/forecast-due-now.json for B02, loan-funding-x14.json for X14; Requests 36, 43, 52).
final class FundingFixtureTests: XCTestCase {
    private func fixture(_ name: String) throws -> JSON {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: name, withExtension: "json"))
        return try JSON.parse(Data(contentsOf: url))
    }

    override func setUp() {
        super.setUp()
        Money.configure(budget: ["currency": "USD", "dateFormat": "iso", "numberFormat": ["decimal": ".", "group": ",", "symbol": "none"]])
    }

    override func tearDown() {
        Money.configure(budget: ["currency": "SAR"])
        super.tearDown()
    }

    func testTheForecastCountsWhatIsDueNowOnceFromTodaysActualBalance() throws {
        let f = try fixture("forecast-due-now")
        let e = f["expected"]
        let (today, through) = (f.text("today"), f.text("through"))
        let data = ReportMath.parseForecast(f["forecast"])
        let whole = ReportMath.forecastPlan(data, accounts: [], start: today, through: through)
        XCTAssertEqual([whole.opening, whole.knownLine[0], whole.knownLine[1], whole.knownLine.last],
                       [e.long("opening"), e.long("opening"), e.long("firstFuturePoint"), e.long("knownClosing")])
        XCTAssertEqual(ReportMath.forecastLine(whole).first, e.long("opening"))
        XCTAssertEqual(ReportMath.forecastLine(whole).last, e.long("forecastClosing"))
        // Each side of a due transfer stays with its own account.
        for (id, key) in [("cash", "cashOnly"), ("savings", "savingsOnly")] {
            let one = ReportMath.forecastPlan(data, accounts: [id], start: today, through: through)
            XCTAssertEqual([one.knownLine[0], one.knownLine[1], one.knownLine.last],
                           [e[key].long("opening"), e[key].long("firstFuturePoint"), e[key].long("knownClosing")], key)
        }
        // The planned loan payments beyond the 350 schedule, once each.
        let loans = whole.items.compactMap { $0.planned }.filter { $0.kind == "loan" }
        XCTAssertEqual(loans.map(\.date), ["2026-12-20", "2027-01-20"])
        XCTAssertEqual(loans.map(\.amount), [-10_000, -10_000])

        let view = ReportMath.forecastView(data, ReportMath.parseBudget(f["budget"], today: today), accounts: ["cash", "savings"], months: 1, start: today)
        let due = Dictionary(view.dueNow.map { ($0.title, $0) }, uniquingKeysWith: { a, _ in a })
        XCTAssertEqual(due["Phone Co"]?.due, "3 due since 2026-10-10")
        XCTAssertEqual(due["Phone Co"]?.counted, "Counted on 2026-12-18")
        XCTAssertEqual(due["Employer"]?.counted, "Not counted until it's entered")
        // A row counted tomorrow keeps its original due date.
        XCTAssertEqual(view.rows.first { $0.title == "Landlord" }?.due, "due 2026-12-17")
        XCTAssertTrue(view.rows.contains { $0.title.hasSuffix("· planned loan payment") })
        XCTAssertFalse(view.incomplete)
    }

    func testX14AMissedJanuaryNeeds600600And700AndKeepsArrearsAt350() throws {
        var seen: [String] = []
        for v in try fixture("loan-funding-x14")["variants"].array {
            let name = v.text("name")
            let category = try XCTUnwrap(v["budget"].rows("categories").first { $0.text("id") == "auto" })
            let row = v["row"]
            // The stored target is 0; the linked goal's target is its plan.
            XCTAssertEqual(category.long("target"), 0, name)
            XCTAssertTrue(EffectiveTarget.linked(category: category, summary: row), name)
            let state = CategoryStatus(category: category, summary: row, month: "2027-02")
            XCTAssertEqual(state.needed, v["expected"].long("needed"), name)
            XCTAssertEqual(state.status, "underfunded", name)
            XCTAssertNotNil(state.progress, name)
            let e = try XCTUnwrap(EffectiveTarget.of(row))
            XCTAssertEqual(e.long("arrears"), v["expected"].long("arrears"), name)
            // A6-F74: the rows under the plan add up to it; earlier months come on top.
            XCTAssertEqual(EffectiveTarget.planParts(e).reduce(0) { $0 + $1.amount }, e.long("amount"), name)
            XCTAssertEqual(EffectiveTarget.earlier(e), e.long("arrears") + e.long("earlierScheduledExtra"), name)
            XCTAssertFalse(EffectiveTarget.overfunded(category: category, summary: row), name)
            seen.append("\(name)=\(state.needed)")
        }
        XCTAssertEqual(seen, ["unscheduled=60000", "schedule350=60000", "openSchedule450=70000", "skipped450=60000"])
    }

    /// A6-F74: the review's shared category on December 17 (funding/tests.rs a6_f74_…): a 400.00 plan
    /// of 335.00 minimums and 65.00 scheduled extra, and November's missed 150.00 on top. X14's
    /// openSchedule450 asks January's open 100 on top as well.
    func testALinkedGoalsPlanPartsAddUpToItAndEarlierMonthsComeOnTop() throws {
        func parts(_ e: JSON) -> [String] { EffectiveTarget.planParts(e).map { "\($0.key)=\($0.amount)" } }
        let shared: JSON = ["amount": 40_000, "paid": 0, "required": 33_500, "scheduledExtra": 6_500, "unscheduledExtra": 0, "arrears": 15_000, "earlierScheduledExtra": 0]
        XCTAssertEqual(parts(shared), ["required=33500", "scheduledExtra=6500"])
        XCTAssertEqual(EffectiveTarget.earlier(shared), 15_000)
        var partPaid = shared
        partPaid["paid"] = 10_000
        partPaid["required"] = 23_500
        XCTAssertEqual(parts(partPaid), ["paid=10000", "required=23500", "scheduledExtra=6500"])

        let open450 = try XCTUnwrap(try fixture("loan-funding-x14")["variants"].array.first { $0.text("name") == "openSchedule450" })
        let e = try XCTUnwrap(EffectiveTarget.of(open450["row"]))
        XCTAssertEqual(parts(e), ["required=35000", "scheduledExtra=10000"])
        XCTAssertEqual(EffectiveTarget.earlier(e), 45_000)
    }

    func testALinkedGoalSnoozesOnlyItsExtraAndIsOverfundedOnlyByWhatIsRemovable() {
        let category: JSON = ["id": "auto", "target": 0, "goal": ["goal_type": "LOAN", "goal_snoozed_at": "2027-01-05"]]
        func row(_ snoozed: Bool, _ unmet: Int64, _ removable: Int64) -> JSON {
            ["available": 50_000, "effectiveTarget": ["amount": 45_000, "snoozed": .bool(snoozed), "unmetRequired": .int(unmet), "removableSurplus": .int(removable)]]
        }
        XCTAssertTrue(EffectiveTarget.snoozed(category: category, summary: row(true, 0, 0), month: "2027-01"))
        XCTAssertFalse(EffectiveTarget.snoozed(category: category, summary: row(true, 15_000, 0), month: "2027-01"), "an uncovered minimum stays visible")
        XCTAssertTrue(EffectiveTarget.overfunded(category: category, summary: row(false, 0, 5_000)))
        XCTAssertFalse(EffectiveTarget.overfunded(category: category, summary: row(false, 0, 0)), "pure carry kept for the plan")
        XCTAssertEqual(EffectiveTarget.amount(category: category, summary: row(false, 0, 0)), 45_000)
    }
}
