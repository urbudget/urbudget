import XCTest
@testable import UrBudget

/// The engine's `targetFields` for `category` alone, as a target editor asks it on the open budget,
/// with December 2026 as the budget's current month unless `current` says otherwise.
func targetFields(_ category: JSON, month: String, from: String? = nil, newChange: Bool = false, current: String = "2026-12") throws -> TargetFields {
    let budget: JSON = ["schemaVersion": 2, "name": "Target", "currency": "USD", "calculationAsOfMonth": .string(current), "accounts": [],
                        "categories": [category], "transactions": [], "assignments": []]
    let params = TargetFields.params(category: category.text("id"), month: month, from: from, newChange: newChange)
    return TargetFields(try NativeCore.engine("targetFields", budget: budget, params: params), month: month)
}

/// Request 59, a target that changes from a later month (target-changes.md), as the iPhone and
/// iPad read it: the list a category keeps, the version in effect in a month, a month row's
/// `targetChange` through the statuses, where a new change can start, and the actions the editor
/// sends.
final class TargetChangesTests: XCTestCase {
    func testEngineVersionsAndMonthFundingTakePrecedence() {
        let row: JSON = ["targetVersions": [["from": "2027-02", "target": 17500,
                    "goal": ["goal_snoozed_at": "2027-02-03 09:30:00+00:00"]]]]
        XCTAssertEqual(TargetChanges.list(row: row).first?.target, 17500)
        XCTAssertTrue(TargetChanges.list(row: nil).isEmpty, "none until the figures come")
        let summary: JSON = ["monthFunding": ["required": 17500, "funded": 2000, "targets": 1, "needed": 15500]]
        let funding = MonthFunding(summary: summary)
        XCTAssertEqual(funding.required, 17500)
        XCTAssertEqual(funding.needed, 15500)
    }

    /// Rent: 1,500.00 each month from June 2026; 1,650.00 from January 2027; 1,700.00 from July.
    private static func goal(_ target: Int64, from month: String, type: String = "NEED") -> JSON {
        ["goal_type": .string(type), "goal_cadence": 1, "goal_cadence_frequency": 1, "goal_needs_whole_amount": true,
         "goal_target": .int(target * 10), "goal_creation_month": .string("\(month)-01")]
    }
    private static func change(_ from: String, _ target: Int64) -> JSON {
        ["from": .string(from), "target": .int(target), "goal": goal(target, from: from)]
    }
    private let rent: JSON = ["id": "rent", "name": "Rent", "group": "Bills", "target": 150_000, "goal": goal(150_000, from: "2026-06"),
                              "targetChanges": [change("2027-01", 165_000), change("2027-07", 170_000)]]
    /// The category's row as the engine sends it, with the list the editor reads (`targetVersions`).
    /// The lists here are well formed and in month order, so the engine's is the stored one.
    private static func row(_ category: JSON) -> JSON { ["id": category["id"], "targetVersions": category["targetChanges"]] }

    /// Only an ordinary target has changes: the editor shows them for no other.
    func testAnOrdinaryTargetIsAnAmountOrAGoalNotALoansOrACards() {
        var none = rent
        none.remove("goal")
        none["target"] = 0
        XCTAssertFalse(TargetChanges.ordinary(none))
        var loan = rent
        loan["goal"] = ["goal_type": "LOAN", "loanAccountIds": ["car"]]
        loan["target"] = 0
        XCTAssertFalse(TargetChanges.ordinary(loan))
        // A card payment category's target, whatever its kind.
        var card = rent
        card["paymentAccountId"] = "visa"
        card["goal"] = Self.goal(50_000, from: "2026-06")
        XCTAssertFalse(TargetChanges.ordinary(card))
        // An amount with no goal is an ordinary target (Set aside each month).
        var plain = rent
        plain.remove("goal")
        XCTAssertTrue(TargetChanges.ordinary(plain))
    }

    /// C-13: a goal imported from YNAB may say when it's due as `goal_target_month` alone; the
    /// engine reads it when there's no `goal_target_date`, and says it in the target's words, which
    /// the app fills in with its date format.
    func testAGoalIsDueByItsDateElseItsImportedMonth() throws {
        var imported = rent
        imported.remove("targetChanges")
        imported["goal"] = ["goal_type": "TBD", "goal_target_month": "2027-06-01"]
        let words = try targetFields(imported, month: "2026-12").words
        XCTAssertEqual(words.dates, ["2027-06-01"])
        XCTAssertEqual(TargetFields.say(words, currency: "USD"), String(localized: "Balance target by \(Money.date("2027-06-01"))"))
        imported["goal"]["goal_target_date"] = "2027-03-15"
        XCTAssertEqual(try targetFields(imported, month: "2026-12").words.dates, ["2027-03-15"])
        // A need with no cadence, or a null one, repeats monthly, as the engine reads it.
        var untimed = imported
        untimed["goal"] = ["goal_type": "NEED", "goal_cadence": .null]
        let fields = try targetFields(untimed, month: "2026-12")
        XCTAssertEqual(TargetFields.say(fields.words, currency: "USD"), String(localized: "Set aside each month"))
        XCTAssertEqual(fields.kindWords, String(localized: "Set aside"))
        // A goal without a kind is a Monthly savings builder: "Monthly funding" on every app.
        untimed["goal"] = ["goal_target": 1_000_000]
        XCTAssertEqual(try targetFields(untimed, month: "2026-12").kindWords, String(localized: "Monthly funding"))
    }

    /// "Changes ahead": the engine's list of the changes after the month shown, each in its words.
    func testTheChangesAhead() throws {
        XCTAssertEqual(try targetFields(rent, month: "2026-12").ahead.map(\.from), ["2027-01", "2027-07"])
        XCTAssertEqual(try targetFields(rent, month: "2027-01").ahead.map(\.from), ["2027-07"])
        XCTAssertTrue(try targetFields(rent, month: "2027-07").ahead.isEmpty)
        // A change ahead's line reads as a target's.
        let first = try XCTUnwrap(try targetFields(rent, month: "2026-12").ahead.first)
        XCTAssertEqual(first.amount, 165_000)
        XCTAssertEqual(TargetFields.say(first.words, currency: "USD"), String(localized: "Set aside each month"))
        // A plain amount has no goal.
        let plain = TargetChanges.list(row: ["targetVersions": [["from": "2027-05", "target": 160_000]]])
        XCTAssertTrue(plain[0].goal.isNull)
    }

    func testAMonthRowsChangeIsTheTargetThatMonthShows() {
        // The engine's row for January has its change.
        let january: JSON = ["id": "rent", "assigned": 150_000, "available": 150_000, "needed": 15_000, "stillNeeded": 15_000, "targetChange": Self.change("2027-01", 165_000)]
        let shown = TargetChanges.forMonth(rent, row: january)
        XCTAssertEqual(shown.long("target"), 165_000)
        XCTAssertEqual(shown["goal"].long("goal_target"), 1_650_000)
        XCTAssertEqual(shown["targetChanges"], rent["targetChanges"], "only the target and goal are the month's")
        XCTAssertEqual(TargetChanges.inEffect(rent, row: january).from, "2027-01")
        XCTAssertEqual(EffectiveTarget.amount(category: rent, summary: january), 165_000)
        XCTAssertEqual(CategoryStatus(summary: january).needed, 15_000)
        // A plain amount each month comes with no goal: the month has none.
        let plain: JSON = ["id": "rent", "targetChange": ["from": "2027-03", "target": 160_000]]
        XCTAssertFalse(TargetChanges.forMonth(rent, row: plain).has("goal"))
        // December's has none: the base.
        let december: JSON = ["id": "rent", "assigned": 150_000, "available": 150_000, "needed": 0]
        XCTAssertNil(TargetChanges.inEffect(rent, row: december).from)
        XCTAssertEqual(TargetChanges.forMonth(rent, row: december), rent)
        XCTAssertEqual(EffectiveTarget.amount(category: rent, summary: december), 150_000)
        // Overfunded against the month's own target: 1,600.00 is more than December's 1,500.00,
        // not January's 1,650.00 (Reduce overfunding's filter).
        // The engine's row says what each month's target asks and that it's active.
        var decemberMore = december
        decemberMore["removableSurplus"] = 10_000
        decemberMore["available"] = 160_000
        decemberMore["assigned"] = 160_000
        decemberMore["targetFundingRequired"] = 150_000
        decemberMore["targetPeriod"] = ["funded": 150_000, "total": 150_000]
        XCTAssertTrue(EffectiveTarget.overfunded(category: rent, summary: decemberMore))
        var januaryMore = january
        januaryMore["available"] = 160_000
        januaryMore["assigned"] = 160_000
        januaryMore["targetFundingRequired"] = 165_000
        januaryMore["targetPeriod"] = ["funded": 160_000, "total": 165_000]
        XCTAssertFalse(EffectiveTarget.overfunded(category: rent, summary: januaryMore))
        // Carry alone has nothing to take.
        var carried = decemberMore
        carried["removableSurplus"] = 0
        carried["assigned"] = 0
        XCTAssertFalse(EffectiveTarget.overfunded(category: rent, summary: carried))
    }

    /// The From month: after the month shown, the budget's current month and the target's start,
    /// and not one that already has a change (the engine's `targetFields`). The editor words two
    /// refusals before saving, as the desktop and Android do; the engine refuses the rest at save.
    func testWhereANewChangeCanStart() throws {
        XCTAssertEqual(try targetFields(rent, month: "2026-12").defaultFrom, "2027-02", "January has a change already")
        var one = rent
        one["targetChanges"] = [Self.change("2027-07", 170_000)]
        XCTAssertEqual(try targetFields(one, month: "2026-12").defaultFrom, "2027-01")
        XCTAssertEqual(try targetFields(one, month: "2027-03").defaultFrom, "2027-04", "after a month ahead shown")
        XCTAssertEqual(try targetFields(one, month: "2026-10").defaultFrom, "2027-01", "after this month, for a month past")
        var later = one
        later["goal"]["goal_creation_month"] = "2027-03-01"
        XCTAssertEqual(try targetFields(later, month: "2026-12").defaultFrom, "2027-04", "after the target's start")

        func refusal(_ category: JSON, month: String, from: String) throws -> String? {
            try targetFields(category, month: month, from: from, newChange: true).fromRefusal?.plain(currency: "USD", dateName: Money.date)
        }
        XCTAssertEqual(try refusal(one, month: "2026-12", from: "2026-12"), String(localized: "Choose a month after \(Dates.monthLabel("2026-12"))."))
        XCTAssertNil(try refusal(one, month: "2026-12", from: "2027-01"))
        // Opened on a month ahead, a new change starts after it.
        XCTAssertEqual(try refusal(one, month: "2027-03", from: "2027-03"), String(localized: "Choose a month after \(Dates.monthLabel("2027-03"))."))
        XCTAssertEqual(try refusal(one, month: "2027-03", from: "2026-12"), String(localized: "Choose a month after \(Dates.monthLabel("2027-03"))."))
        XCTAssertEqual(try refusal(one, month: "2026-12", from: "2027-07"), "There's already a change from \(Dates.monthLabel("2027-07")).")
        // Up to the target's start the grid doesn't offer it, and saving there is the engine's to refuse.
        XCTAssertNil(try refusal(later, month: "2026-12", from: "2027-03"))
        XCTAssertFalse(try targetFields(later, month: "2026-12").fromLimits.allows("2027-03"))
    }

    /// Request 65: the From month's grid offers only months a new change can start in, so it never
    /// picks one the save refuses: none up to this month, the month shown or the target's start,
    /// and none with a change already.
    func testTheFromGridOffersOnlyTheMonthsAChangeCanStartIn() throws {
        var later = rent
        later["goal"] = Self.goal(150_000, from: "2027-03")
        for (category, month) in [(rent, "2026-12"), (rent, "2027-04"), (rent, "2026-09"), (later, "2026-12")] {
            let fields = try targetFields(category, month: month)
            var offered = 0
            for index in 0..<36 {
                let from = Dates.addMonths("2026-01", index)
                guard fields.fromLimits.allows(from) else { continue }
                XCTAssertNil(try targetFields(category, month: month, from: from, newChange: true).fromRefusal, "\(month): \(from)")
                offered += 1
            }
            XCTAssertGreaterThan(offered, 0)
            // It opens on the month a new change starts in unless another is picked.
            XCTAssertTrue(fields.fromLimits.allows(fields.defaultFrom))
            XCTAssertEqual(fields.fromLimits.openingYear(fields.defaultFrom, current: "2026-12"), Dates.year(fields.defaultFrom))
        }
        let limits = try targetFields(rent, month: "2026-12").fromLimits
        XCTAssertFalse(limits.allows("2026-12"))
        XCTAssertFalse(limits.allows("2027-01"), "January has a change already")
        XCTAssertTrue(limits.allows("2027-02"))
        XCTAssertFalse(limits.allows("2027-07"))
        XCTAssertFalse(limits.reaches(2026), "no year before the first month it can start in")
        XCTAssertTrue(limits.reaches(2027))
    }

    /// The target's own Starts goes up to the month before its first change, never onto or past
    /// it: the engine would then leave that change out with no word said. With no changes it's open.
    func testStartsStopsBeforeTheFirstChange() throws {
        let limits = try targetFields(rent, month: "2026-12").startLimits
        XCTAssertEqual(limits.latest, "2026-12")
        XCTAssertTrue(limits.allows("2026-06"), "where it starts now")
        XCTAssertTrue(limits.allows("2026-12"))
        XCTAssertFalse(limits.allows("2027-01"), "January's change would be dropped")
        XCTAssertFalse(limits.allows("2027-08"))
        var plain = rent
        plain.remove("targetChanges")
        XCTAssertNil(try targetFields(plain, month: "2026-12").startLimits.latest)
    }

    /// The editor sends its form, not a goal: the engine builds the goal from it.
    func testTheActionsTheEditorSends() {
        let opened = TargetTiming(start: "2026-06", due: "2027-01-28")
        let form = opened.form(amount: 165_000, month: "2026-12", from: "2027-01", newChange: true)
        XCTAssertEqual(form, ["fields": ["behaviour": "set", "cadence": 1, "interval": 1, "weekday": 0, "monthDay": 0,
                                         "due": "2027-01-28", "start": "2026-06"],
                              "amount": 165_000, "month": "2026-12", "from": "2027-01", "newChange": true])
        XCTAssertEqual(TargetChanges.setAction(category: "rent", form: form),
                       ["type": "setTargetChange", "categoryId": "rent", "form": form])
        let own = TargetTiming(start: "2026-06", due: "2026-12-28")
            .form(amount: 160_000, month: "2026-12", from: nil, snoozed: true)
        XCTAssertEqual(own["from"], .null)
        XCTAssertEqual(own["snoozed"], true, "the switch, where the page shows it")
        XCTAssertFalse(TargetTiming(start: "2026-12", due: "2026-12-28").form(amount: 1, month: "2026-12", from: nil).has("snoozed"),
                       "none where it doesn't: a snooze stays as stored")
        XCTAssertEqual(TargetChanges.setTargetAction(category: "rent", form: own, treatment: "setAside"),
                       ["type": "setTarget", "categoryId": "rent", "form": own, "treatment": "setAside"])
        XCTAssertEqual(TargetChanges.setTargetAction(category: "rent", form: own), ["type": "setTarget", "categoryId": "rent", "form": own])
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

    /// The editor's form for `target` each month, as it opens on the sample's Groceries (a plain
    /// amount each month) in the month shown: saved so, it stays a plain amount, or becomes the
    /// first target of one that has none.
    private func form(_ store: BudgetStore, _ target: Int64) -> JSON {
        TargetTiming(start: store.month, due: "\(store.month)-28").form(amount: target, month: store.month, from: nil)
    }

    /// Changes written as a newer app would, beside an ordinary target.
    private func withChanges(_ store: BudgetStore, _ id: String) async throws -> JSON {
        let next = Dates.addMonths(Dates.currentMonth, 1), later = Dates.addMonths(Dates.currentMonth, 6)
        try await store.saveTarget(category: id, form: form(store, 40_000))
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

    /// H-13: how the Forecast counts the target goes with it (a choice with no target is stale,
    /// and would come back with the next target made); one Undo brings both back.
    func testRemovingTheTargetRemovesItsForecastTreatment() async throws {
        let (store, id) = try await store("Forecast treatment removed")
        try await store.saveTarget(category: id, form: form(store, 40_000), treatment: "setAside")
        XCTAssertEqual(store.budget?.row("categories", id: id)?.text("forecastTreatment"), "setAside")
        try await store.removeTarget(category: id)
        var saved = try XCTUnwrap(store.budget?.row("categories", id: id))
        XCTAssertFalse(saved.has("goal"))
        XCTAssertFalse(saved.has("forecastTreatment"))
        store.undo()
        await settled(store)
        saved = try XCTUnwrap(store.budget?.row("categories", id: id))
        XCTAssertEqual(saved.long("target"), 40_000)
        XCTAssertEqual(saved.text("forecastTreatment"), "setAside")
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
        XCTAssertFalse(TargetChanges.ordinary(saved), "ignored without a target")
        try await store.saveTarget(category: id, form: form(store, 30_000))
        saved = try XCTUnwrap(store.budget?.row("categories", id: id))
        XCTAssertEqual(saved.long("target"), 30_000)
        XCTAssertEqual(saved["goal"], monthly(30_000, from: store.month), "set aside each month from the month shown")
        XCTAssertFalse(saved.has("targetChanges"))
        XCTAssertNil(store.error)
    }

    /// The editor's saves send its form, and no goal: the engine builds the goal from it.
    func testTheEditorsSavesSendTheFormNotAGoal() async throws {
        let (store, id) = try await store("Target form sent")
        // Set aside each Saturday instead, from the month shown, counted as money set aside.
        var timing = TargetTiming(start: store.month, due: "\(store.month)-28")
        timing.cadence = 2
        timing.weekday = 6
        let form = timing.form(amount: 12_000, month: store.month, from: nil, snoozed: false)
        let sent = SentSteps()
        NativeCore.answering = { @Sendable method, params in
            if method == "edit_budget" { sent.steps += params["steps"].array }
            return nil
        }
        defer { NativeCore.answering = nil }
        try await store.saveTarget(category: id, form: form, treatment: "setAside")
        XCTAssertEqual(sent.steps.map { $0["params"]["action"] },
                       [["type": "setTarget", "categoryId": .string(id), "form": form, "treatment": "setAside"]])
        var saved = try XCTUnwrap(store.budget?.row("categories", id: id))
        XCTAssertEqual(saved.long("target"), 12_000)
        XCTAssertEqual(saved["goal"]["goal_cadence"], 2)
        XCTAssertEqual(saved["goal"]["goal_day"], 6)
        XCTAssertEqual(saved.text("forecastTreatment"), "setAside")
        // A change from next month on Sundays, as the new-change page sends it.
        let next = Dates.addMonths(store.month, 1)
        var change = try await store.targetFields(category: saved.text("id"), from: next, newChange: true).timing
        XCTAssertEqual(change.weekday, 6, "a new change opens on the target in effect")
        change.weekday = 0
        let changeForm = change.form(amount: 15_000, month: store.month, from: next, newChange: true)
        try await store.saveTargetChange(category: id, form: changeForm)
        XCTAssertEqual(sent.steps.last?["params"]["action"], ["type": "setTargetChange", "categoryId": .string(id), "form": changeForm])
        XCTAssertFalse(sent.steps.contains { $0["params"]["action"].has("goal") }, "no goal is sent")
        saved = try XCTUnwrap(store.budget?.row("categories", id: id))
        let made = try XCTUnwrap(saved["targetChanges"].array.first)
        XCTAssertEqual(made.text("from"), next)
        XCTAssertEqual(made.long("target"), 15_000)
        XCTAssertEqual(made["goal"]["goal_day"], 0)
        XCTAssertEqual(made["goal"].text("goal_creation_month"), "\(next)-01")
        XCTAssertNil(store.error)
    }
}

/// What the store sent the engine to save (`edit_budget`'s steps).
private final class SentSteps: @unchecked Sendable {
    var steps: [JSON] = []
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
            // The list the editor reads: December's row's, as the engine reads the stored one.
            let december = try NativeCore.engine("calculate", budget: budget, params: ["month": fixture["asOfMonth"]])
                .rows("categories").first { $0.text("id") == id }
            let versions = TargetChanges.list(row: december)
            XCTAssertEqual(versions.map(\.from), item["versions"].array.map { $0.text("from") }, name)
            XCTAssertEqual(versions.map(\.target), item["versions"].array.map { $0.long("target") }, name)
            for (month, expected) in item["expected"].object.sorted(by: { $0.key < $1.key }) {
                let summary = try NativeCore.engine("calculate", budget: budget, params: ["month": .string(month)])
                let row = try XCTUnwrap(summary.rows("categories").first { $0.text("id") == id }, "\(name) \(month)")
                let at = "\(name) \(month)"
                let version = TargetChanges.inEffect(category, row: row)
                XCTAssertEqual(version.target, expected.long("target"), at)
                XCTAssertEqual(version.from, expected["from"].isNull ? nil : expected.text("from"), at)
                XCTAssertEqual(TargetChanges.forMonth(category, row: row).long("target"), expected.long("target"), at)
                XCTAssertEqual(EffectiveTarget.amount(category: category, summary: row), expected.long("target"), at)
                let state = CategoryStatus(summary: row)
                XCTAssertEqual(state.needed, expected.long("needed"), at)
                XCTAssertEqual(state.indicator, expected.text("indicator"), at)
                XCTAssertEqual(row.long("targetFundingFunded"), expected.long("funded"), at)
                // The list the editor reads gives the same version as the engine's month row.
                let listed = versions.last { ($0.from ?? "") <= month } ?? TargetChanges.base(category)
                XCTAssertEqual(listed.from, version.from, "\(at): the editor's list")
                XCTAssertEqual(listed.target, version.target, "\(at): the editor's list")
            }
        }
    }

    private func store(_ name: String) async throws -> (BudgetStore, String) {
        let store = BudgetStore(repository: try await TestLibrary.repository())
        store.createBudget(name: name, currency: "USD", sample: true)
        await settled(store)
        let groceries = try XCTUnwrap(store.budget?.rows("categories").first { $0.text("name") == "Groceries" }).text("id")
        // 400.00 each month, started two months ago, as the editor saves it.
        var timing = TargetTiming(start: store.month, due: "\(store.month)-28")
        timing.start = Dates.addMonths(Dates.currentMonth, -2)
        try await store.saveTarget(category: groceries, form: timing.form(amount: 40_000, month: store.month, from: nil))
        XCTAssertEqual(store.budget?.row("categories", id: groceries)?["goal"], monthly(40_000, from: timing.start))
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
        // Saved as the new-change page saves it: the target in effect, from next month.
        var category = try XCTUnwrap(store.budget?.row("categories", id: id))
        try await store.saveTargetChange(category: id, form: try await store.targetFields(category: id, from: next, newChange: true).timing
            .form(amount: 45_000, month: store.month, from: next, newChange: true))
        category = try XCTUnwrap(store.budget?.row("categories", id: id))
        XCTAssertEqual(category.long("target"), 40_000, "the target itself stays")
        XCTAssertEqual(TargetChanges.list(row: row(store, id)).map(\.from), [next])
        XCTAssertEqual(TargetChanges.list(row: row(store, id)).first?.target, 45_000)
        XCTAssertEqual(TargetChanges.list(row: row(store, id)).first?.goal.text("goal_creation_month"), "\(next)-01")
        let ahead = try await store.targetFields(category: id, from: nil, newChange: false).ahead
        XCTAssertEqual(ahead.count, 1)
        // This month keeps the target it had; the next has the change.
        XCTAssertNil(TargetChanges.inEffect(category, row: row(store, id)).from)
        store.selectMonth(next)
        await settled(store)
        XCTAssertEqual(TargetChanges.inEffect(category, row: row(store, id)).from, next)
        XCTAssertEqual(EffectiveTarget.amount(category: category, summary: row(store, id)), 45_000)
        // An earlier month is refused, by the editor's read and by the engine.
        let limits = try await store.targetFields(category: id, from: nil, newChange: true).fromLimits
        XCTAssertFalse(limits.allows(Dates.currentMonth))
        do {
            try await store.saveTargetChange(category: id, form: try await store.targetFields(category: id, from: Dates.currentMonth, newChange: true).timing
                .form(amount: 50_000, month: store.month, from: Dates.currentMonth, newChange: true))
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
        let ahead = try await store.targetFields(category: id, from: now, newChange: false).ahead
        XCTAssertEqual(ahead.map(\.from), [later])
        // Snoozed this month, as the editor's switch saves it on the change.
        try await store.saveTargetChange(category: id, form: try await store.targetFields(category: id, from: now, newChange: false).timing
            .form(amount: 44_000, month: store.month, from: now, snoozed: true))
        category = try XCTUnwrap(store.budget?.row("categories", id: id))
        XCTAssertEqual(category.long("target"), 40_000, "the target before it stays")
        XCTAssertEqual(TargetChanges.list(row: row(store, id)).map(\.target), [44_000, 48_000])
        XCTAssertEqual(EffectiveTarget.amount(category: category, summary: row(store, id)), 44_000)
        XCTAssertTrue(CategoryStatus(summary: row(store, id)).snoozed)
        // The editor opens with its switch on, and a new change from it without the month's snooze.
        let reopened = try await store.targetFields(category: id, from: now, newChange: false)
        XCTAssertEqual(reopened.amount, 44_000)
        XCTAssertTrue(reopened.snoozed)
        let next = try await store.targetFields(category: id, from: Dates.addMonths(now, 1), newChange: true)
        XCTAssertFalse(next.snoozed)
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
        XCTAssertEqual(TargetChanges.list(row: row(store, id)).map(\.from), [later])
        XCTAssertNil(store.error)
    }
}

/// The target editor's fields that drive its date picker (Request 65), and a loan's payment made
/// the target. The goal a save writes is the engine's, built from the editor's form
/// (target_changes/form.rs; TargetFormFixtureTests).
final class TargetTimingTests: XCTestCase {
    /// Request 65: a target due once whose Starts (or a change's From) is moved past its date has
    /// the date follow it into that month, which the engine refuses as it was (target-form.json's
    /// startMovedPastTheDate and newChangeDueBeforeItsMonth); and its date's own field can't go
    /// before the month it starts.
    func testADateDueOnceFollowsTheMonthItStarts() throws {
        XCTAssertEqual(TargetTiming.due("2027-01-31", startingIn: "2027-02", once: true), "2027-02-28", "the month's last day")
        XCTAssertEqual(TargetTiming.due("2027-01-05", startingIn: "2027-03", once: true), "2027-03-05")
        XCTAssertEqual(TargetTiming.due("2027-05-15", startingIn: "2027-03", once: true), "2027-05-15", "after it already")
        XCTAssertEqual(TargetTiming.due("2027-03-01", startingIn: "2027-03", once: true), "2027-03-01")
        XCTAssertEqual(TargetTiming.due("2027-01-15", startingIn: "2027-03", once: false), "2027-01-15", "a repeating one's first date stays")
        XCTAssertEqual(TargetTiming.due("", startingIn: "2027-03", once: true), "")
        XCTAssertEqual(TargetTiming.earliestDue(startingIn: "2027-03", once: true), "2027-03-01")
        XCTAssertNil(TargetTiming.earliestDue(startingIn: "2027-03", once: false))
        // Needed by 15 January, its start moved to March: the form sends the date in March.
        let source: JSON = ["goal_type": "NEED", "goal_cadence": 0, "goal_cadence_frequency": 1, "goal_needs_whole_amount": true,
                            "goal_target": 1_000_000, "goal_creation_month": "2026-12-01", "goal_target_date": "2027-01-15"]
        let trip: JSON = ["id": "trip", "name": "Trip", "group": "Saving", "target": 100_000, "goal": source]
        var timing = try targetFields(trip, month: "2026-12").timing
        XCTAssertTrue(timing.once)
        timing.start = "2027-03"
        timing.due = TargetTiming.due(timing.due, startingIn: timing.start, once: timing.once)
        XCTAssertEqual(timing.form(amount: 100_000, month: "2026-12", from: nil)["fields"]["due"], "2027-03-15")
        // A new change from May of it, the same.
        var change = try targetFields(trip, month: "2026-12", from: "2027-05", newChange: true).timing
        change.due = TargetTiming.due(change.due, startingIn: "2027-05", once: change.once)
        XCTAssertEqual(change.form(amount: 100_000, month: "2026-12", from: "2027-05", newChange: true)["fields"]["due"], "2027-05-15")
        // A balance by a date is due once too; a monthly need isn't.
        XCTAssertTrue(TargetTiming(behaviour: "TBD", start: "2027-01", due: "2027-06-01").once)
        XCTAssertFalse(TargetTiming(behaviour: "set", cadence: 1, start: "2027-01", due: "").once)
        XCTAssertFalse(TargetTiming(behaviour: "set", cadence: 13, start: "2027-01", due: "2027-06-01").once)
    }
}

/// The shared target form (shared/fixtures/target-form.json) through the iPhone's editor: the form
/// it sends for a case's fields is the fixture's, and where a case saves the fields as they opened,
/// the editor opens on them.
final class TargetFormFixtureTests: XCTestCase {
    private static let fixture: JSON = {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .appendingPathComponent("../../shared/fixtures/target-form.json")
        return (try? JSON.parse(Data(contentsOf: url))) ?? [:]
    }()

    /// What the editor sends for `timing` with the case's amount, month, change and switch.
    private func form(_ item: JSON, _ timing: TargetTiming) -> JSON {
        let form = item["form"]
        return timing.form(amount: form.long("amount"), month: form.text("month"), from: form["from"].isNull ? nil : form.text("from"),
                           newChange: form.flag("newChange"), snoozed: form["snoozed"].isNull ? nil : form.flag("snoozed"))
    }

    /// Every case the editor could send (all seven fields, not the fields as they opened, which it
    /// leaves to the engine): its form. The goal or refusal the engine gives for it is checked
    /// against the same cases in target_changes/form/tests.rs.
    func testTheFormTheEditorSends() throws {
        let cases = Self.fixture["cases"].array
        XCTAssertGreaterThanOrEqual(cases.count, 82, "shared/fixtures/target-form.json")
        var checked = 0
        for item in cases {
            let name = item.text("name"), fields = item["form"]["fields"]
            guard !item["form"].has("opened"), fields.object.count == 7 else { continue }
            let timing = TargetTiming(behaviour: fields.text("behaviour"), cadence: Int(fields.long("cadence")),
                                      interval: Int(fields.long("interval")), weekday: Int(fields.long("weekday")),
                                      monthDay: Int(fields.long("monthDay")), start: fields.text("start"), due: fields.text("due"))
            XCTAssertEqual(form(item, timing), item["form"], name)
            checked += 1
        }
        XCTAssertGreaterThan(checked, 60)
    }

    /// Cases saved with the fields as they opened: the editor opens on them, the engine's
    /// `targetFields` read of the version it edits, as its page asks it (an interval or a day of
    /// 0, a goal without a kind, a date given as a month, a change ahead, the version a new change
    /// copies).
    func testTheEditorOpensOnTheFieldsTheEngineReads() throws {
        let names = ["plainAmountStaysPlain", "unchangedWeeklySavesAsItWas", "everyOtherWeekAmountOnlyKeepsAnchor",
                     "unchangedImportSavesAsItWas", "importWithoutStartStillHasNone", "intervalZeroReadsAsOne",
                     "monthDayZeroReadsAsTheFirst", "nullWholeAmountFlagStays", "typelessGoalIsMonthlyFunding",
                     "importWithAMonthForItsDate", "snoozeSwitchOffClearsASnooze", "storedChangeSavedAsItWas",
                     "newChangeCarriesTheWeeksOn", "newChangeCopiesTheChangeInEffect", "newChangeLeavesTheMonthsSnoozeBehind"]
        for name in names {
            let item = try XCTUnwrap(Self.fixture["cases"].array.first { $0.text("name") == name }, name)
            let form = item["form"], month = form.text("month"), category = item["category"]
            let from: String? = form["from"].isNull ? nil : form.text("from")
            let opened = try targetFields(category, month: month, from: from, newChange: form.flag("newChange"), current: month)
            XCTAssertEqual(self.form(item, opened.timing), form, name)
            if from == nil { XCTAssertEqual(opened.amount, category.long("target"), name) }
        }
    }
}
