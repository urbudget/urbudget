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

    func testConfirmationKeepsTheSharedFutureGap() throws {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .appendingPathComponent("../../shared/fixtures/assignment-confirmation.json")
        let fixture = try JSON.parse(Data(contentsOf: url))
        let summary = fixture["summary"]
        let changes: [JSON] = [["id": "food", "before": 0, "after": fixture["target"]]]
        let result = QuickAssignLimit.expecting(["action": [:]], changes: changes, unassignedAfter: summary.long("readyToAssign"), funding: summary)
        XCTAssertEqual(result["action"]["expectedChanges"], .array(changes))
        XCTAssertEqual(result["action"]["expectedFunding"], fixture["expectedFunding"])
        var group = summary
        group["capacity"] = .int(1000)
        let selected = QuickAssignLimit.expecting(["action": [:]], changes: changes, unassignedAfter: 0, funding: group)
        var expected = fixture["expectedFunding"]
        expected["capacity"] = .int(1000)
        XCTAssertEqual(selected["action"]["expectedFunding"], expected)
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
        // Each change from what the category had when shown: the engine refuses it once that moved.
        let expecting = QuickAssignLimit.expecting(params, changes: [["id": "rent", "before": 12_000, "after": 50_000, "name": "Rent"]], unassignedAfter: 0)
        XCTAssertEqual(expecting["action"]["expectedUnassignedAfter"], .int(0))
        XCTAssertEqual(expecting["action"]["limitToAvailable"], false)
        XCTAssertEqual(expecting["action"]["expectedChanges"], [["id": "rent", "before": 12_000, "after": 50_000]])
        XCTAssertEqual(expecting["action"]["categories"], ["rent"])
    }

    func testATargetAndItsTreatmentSaveAsOneChange() async throws {
        let repository = try await TestLibrary.repository()
        let store = BudgetStore(repository: repository)
        store.createBudget(name: "Forecast treatment", currency: "USD", sample: true)
        await settled(store)
        let groceries = try XCTUnwrap(store.budget?.rows("categories").first { $0.text("name") == "Groceries" }).text("id")
        // The target editor's form: 4,000.00 each month, its fields as they opened on the sample's plain amount.
        let form = TargetTiming(start: store.month, due: "\(store.month)-28").form(amount: 400_000, month: store.month, from: nil)
        let before = try await store.query("forecastTreatment", ["categoryId": .string(groceries), "today": .string(Dates.today), "form": form])
        XCTAssertTrue(before.flag("eligible"))
        XCTAssertTrue(before.flag("offer"))
        XCTAssertEqual(before.rows("options").map { $0.text("treatment") }, ["automatic", "everyday", "setAside"])

        let target = try XCTUnwrap(store.budget?.row("categories", id: groceries)).long("target")
        try await store.saveTarget(category: groceries, form: form, treatment: "setAside")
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
        // It needs far more than Unassigned holds, each month.
        try await store.saveTarget(category: rent, form: TargetTiming(start: store.month, due: "\(store.month)-28")
            .form(amount: 100_000_000, month: store.month, from: nil))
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
            try await store.committing("workflow", QuickAssignLimit.expecting(params, changes: whole.rows("changes"), unassignedAfter: whole.long("unassignedAfter")))
            XCTFail("A preview of other changes must be refused")
        } catch {}
        XCTAssertEqual(store.revision, revision)
        try await store.committing("workflow", QuickAssignLimit.expecting(params, changes: limited.rows("changes"), unassignedAfter: limited.long("unassignedAfter")))
        if let change = limited.rows("changes").first {
            XCTAssertEqual(store.summary?.rows("categories").first { $0.text("id") == rent }?.long("assigned"), change.long("after"))
        }
        XCTAssertNil(store.error)
    }

    /// A preview applied after the category's Assigned moved is refused, even when it would end on
    /// the same amount: "+500.00" shown must not quietly add 400.00.
    func testUnderfundedIsRefusedOnceAssignedMovedEvenToTheSameEnd() async throws {
        let store = BudgetStore(repository: try await TestLibrary.repository())
        store.createBudget(name: "Moved since the preview", currency: "USD", sample: true)
        await settled(store)
        let groceries = try XCTUnwrap(store.budget?.rows("categories").first { $0.text("name") == "Groceries" }).text("id")
        let month = store.month
        let assigned: () -> Int64 = { store.summary?.rows("categories").first { $0.text("id") == groceries }?.long("assigned") ?? 0 }
        let start = assigned()
        try await store.saveTarget(category: groceries, form: TargetTiming(start: month, due: "\(month)-28")
            .form(amount: start + 50_000, month: month, from: nil))
        let preview = try await store.query("underfundedPreview", QuickAssignLimit.previewParams(month: month, categories: [groceries], limit: false))
        let change = try XCTUnwrap(preview.rows("changes").first)
        XCTAssertEqual(change.long("before"), start)
        store.assign(category: groceries, amount: start + 10_000)
        await settled(store)
        let params = quickAssignParams(try XCTUnwrap(store.budget), month: month, mode: "underfunded", categories: [groceries], limit: false)
        let revision = store.revision
        do {
            try await store.committing("workflow", QuickAssignLimit.expecting(params, changes: preview.rows("changes"), unassignedAfter: preview.long("unassignedAfter")))
            XCTFail("A preview from another Assigned must be refused")
        } catch {}
        XCTAssertEqual(store.revision, revision)
        XCTAssertEqual(assigned(), start + 10_000)
        // A fresh look applies.
        let fresh = try await store.query("underfundedPreview", QuickAssignLimit.previewParams(month: month, categories: [groceries], limit: false))
        try await store.committing("workflow", QuickAssignLimit.expecting(params, changes: fresh.rows("changes"), unassignedAfter: fresh.long("unassignedAfter")))
        XCTAssertEqual(assigned(), change.long("after"))
        XCTAssertNil(store.error)
    }

    /// The Budget's and Unassigned's figures are the engine's: each group's totals, the month's
    /// funding, a category's moves, and Quick assign's options and preview, which applies as shown.
    func testTheBudgetsAndUnassignedsFiguresAreTheEngines() async throws {
        let store = BudgetStore(repository: try await TestLibrary.repository())
        store.createBudget(name: "Engine figures", currency: "USD", sample: true)
        await settled(store)
        let month = store.month
        var summary = try XCTUnwrap(store.summary)
        let model = buildBudgetModel(budget: try XCTUnwrap(store.budget), summary: summary, month: month)
        let groups = summary.rows("groups")
        for group in model.groups where group.name != HiddenGroup {
            let engine = try XCTUnwrap(groups.first { $0.text("name") == group.name }, group.name)
            XCTAssertEqual(group.assigned, engine.long("assigned"), group.name)
            XCTAssertEqual(group.available, engine.long("available"), group.name)
        }
        XCTAssertTrue(model.groups.contains { $0.assigned != 0 })
        let funding = MonthFunding(summary: summary)
        XCTAssertEqual(funding.percent, Int(summary["monthFunding"].long("percent")))
        XCTAssertEqual(funding.leftAfterTargets.map { $0 + funding.monthTargets }, funding.expectedIncome)

        // Moves: 10.00 more for Groceries, after what was assigned before moves were itemised.
        let groceries = try XCTUnwrap(store.budget?.rows("categories").first { $0.text("name") == "Groceries" }).text("id")
        let assigned: () -> Int64 = { store.summary?.rows("categories").first { $0.text("id") == groceries }?.long("assigned") ?? 0 }
        let start = assigned()
        store.assign(category: groceries, amount: start + 1_000)
        await settled(store)
        let moves = try await categoryMoves(store, category: groceries, month: month)
        XCTAssertEqual(moves.last?.amount, 1_000)
        XCTAssertEqual(moves.last?.what, "Assigned")
        XCTAssertEqual(moves.reduce(0) { $0 + $1.amount }, start + 1_000, "the moves add up to Assigned")
        if start != 0 { XCTAssertEqual(moves.first.map { [$0.id, $0.what] }, ["earlier", "Earlier changes"]) }

        // Quick assign: every option at once, and one option's preview, which applies as shown.
        summary = try XCTUnwrap(store.summary)
        let outcomes = try await quickAssignOutcomes(store)
        let options = quickAssignModes.filter { outcomes[$0.id] != nil && outcomes[quickAssignChanges($0.id)] ?? 0 > 0 }
        let mode = try XCTUnwrap(options.first, "some option changes something")
        let params = quickAssignReadParams(try XCTUnwrap(store.budget), month: month, mode: mode.id)
        let preview = try await store.query("autoAssignPreview", params)
        XCTAssertEqual(preview.long("net"), outcomes[mode.id], mode.id)
        XCTAssertEqual(Int64(preview.rows("changes").count), outcomes[quickAssignChanges(mode.id)], mode.id)
        XCTAssertEqual(preview.long("unassignedBefore"), summary.long("readyToAssign"))
        let before = summary.long("assigned")
        var apply = quickAssignParams(try XCTUnwrap(store.budget), month: month, mode: mode.id)
        if mode.id == "underfunded" {
            apply = QuickAssignLimit.expecting(apply, changes: preview.rows("changes"), unassignedAfter: preview.long("unassignedAfter"), funding: preview)
        }
        try await store.committing("workflow", apply)
        await settled(store)
        summary = try XCTUnwrap(store.summary)
        XCTAssertEqual(summary.long("assigned") - before, preview.long("net"))
        XCTAssertEqual(summary.long("readyToAssign"), preview.long("unassignedAfter"))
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
        // The engine's figures for the whole budget, as it wrote them.
        let data = ReportMath.parseForecast(f["forecast"])
        XCTAssertEqual(ReportMath.days(from: today, through: through, limit: 2000).count, data.line.count)
        XCTAssertEqual([data.opening, data.known[0], data.known[1], data.known.last],
                       [e.long("opening"), e.long("opening"), e.long("firstFuturePoint"), e.long("knownClosing")])
        XCTAssertEqual(data.line.first, e.long("opening"))
        XCTAssertEqual(data.line.last, e.long("forecastClosing"))
        XCTAssertEqual(data.end, e.long("forecastClosing"))
        // The planned loan payments beyond the 350 schedule, once each.
        let loans = data.comingUp.compactMap { $0.planned }.filter { $0.kind == "loan" }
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
        XCTAssertEqual(view.missing, [])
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
            let state = CategoryStatus(summary: row)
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

    /// Whether a linked goal is snoozed is the engine's (`snoozed` on the row, funding/row_words tests).
    func testALinkedGoalIsOverfundedOnlyByWhatIsRemovable() {
        let category: JSON = ["id": "auto", "target": 0, "goal": ["goal_type": "LOAN", "goal_snoozed_at": "2027-01-05"]]
        func row(_ snoozed: Bool, _ unmet: Int64, _ removable: Int64) -> JSON {
            ["available": 50_000, "removableSurplus": .int(removable),
             "effectiveTarget": ["amount": 45_000, "snoozed": .bool(snoozed), "unmetRequired": .int(unmet), "removableSurplus": .int(removable)]]
        }
        XCTAssertTrue(EffectiveTarget.overfunded(category: category, summary: row(false, 0, 5_000)))
        XCTAssertFalse(EffectiveTarget.overfunded(category: category, summary: row(false, 0, 0)), "pure carry kept for the plan")
        XCTAssertEqual(EffectiveTarget.amount(category: category, summary: row(false, 0, 0)), 45_000)
    }
    /// As MonthFundingTest.kt unassignedSaysHowFarItGoes.
    func testUnassignedSaysHowFarItGoes() {
        func of(_ unassigned: Int64, _ needed: Int64, _ targets: Int, _ covers: Int64?) -> UnassignedStanding {
            UnassignedStanding(unassigned, needed: needed, targets: targets, covers: covers)
        }
        XCTAssertEqual(of(-25_000, 144_800, 10, 0), .over)
        XCTAssertEqual(of(0, 144_800, 10, 0), .allAssigned)
        XCTAssertEqual(of(60_000, 0, 10, 0), .ready, "nothing needs it")
        XCTAssertEqual(of(60_000, 144_800, 10, nil), .ready, "not worked out yet")
        XCTAssertEqual(of(60_000, 144_800, 10, 0), .ready, "held for later months")
        XCTAssertEqual(of(60_000, 6_800, 0, 6_800), .ready, "only overspending, no targets")
        XCTAssertEqual(of(60_000, 144_800, 10, 60_000), .part(covers: 60_000, needed: 144_800))
        XCTAssertEqual(of(144_800, 144_800, 10, 144_800), .enough(left: 0))
        XCTAssertEqual(of(833_964, 144_800, 10, 144_800), .enough(left: 689_164))
    }
}
