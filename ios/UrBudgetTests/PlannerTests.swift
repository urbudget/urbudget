import Observation
import XCTest
@testable import UrBudget

/// The Budget calendar and a category's plan (Requests 72 and 73) on the iPhone: the changes kept
/// and taken back, what each editor asks of the plan, and the whole way through the engine, from a
/// change made to its steps saved and undone.
@MainActor
final class PlannerTests: XCTestCase {
    private let groceries: JSON = ["id": "food", "name": "Groceries", "group": "Everyday", "target": 50_000]

    /// A plan of December 2026 and the six months after it, with a category whose target is 500.00
    /// each month, and `more` of what the engine says of it.
    private func plan(_ more: JSON = [:], target: Int64 = 50_000, addsUp: Bool = true, versions: JSON? = nil) -> Plan {
        let months = (0...6).map { i -> JSON in
            let month = Dates.addMonths("2026-12", i)
            return ["month": .string(month), "planned": .bool(i > 0), "targets": .int(target), "expected": [], "ending": [:],
                    "categories": [["id": "food", "monthTarget": .int(target), "hasTarget": true, "assigned": .int(target), "activity": .int(-target),
                                    "available": .int(Int64(i) * 1_000), "carried": 0]]]
        }
        var json: JSON = ["currentMonth": "2026-12", "months": .array(months), "shortfalls": [], "usual": [], "steps": [], "changes": [:], "incomeChanges": [],
                          "targetVersions": ["food": versions ?? [["from": .null, "target": .int(target), "addsUp": .bool(addsUp)]]]]
        for (key, value) in more.object { json[key] = value }
        return Plan(json)
    }

    /// What a page's loader holds once `value` was read at the budget's `version`.
    private func loaded<Value>(_ value: Value, stamp: Int = 1) -> Loaded<Value> {
        let ask = PageAsk(scope: "planner", version: stamp)
        var loaded = Loaded<Value>()
        loaded.ask(ask, kept: nil)
        loaded.finished(value, for: ask)
        return loaded
    }

    // MARK: Editors

    func testAMonthOpensOnItselfAloneAndAsksForItsTargetOnlyOnceItsChanged() {
        let edit = PlanMonthEdit(category: groceries, from: "2027-02", through: "2027-02", before: plan())
        XCTAssertTrue(edit.can)
        XCTAssertEqual(edit.reach, .only)
        XCTAssertTrue(edit.edits.isEmpty, "its own target is no change")
        edit.pick(60_000)
        XCTAssertEqual(edit.edits, [.target(category: "food", from: "2027-02", through: "2027-02", amount: 60_000)])
        edit.reach = .on
        XCTAssertEqual(edit.edits, [.target(category: "food", from: "2027-02", through: nil, amount: 60_000)])
        edit.reach = .several
        edit.through = "2027-04"
        XCTAssertEqual(edit.edits, [.target(category: "food", from: "2027-02", through: "2027-04", amount: 60_000)])
        XCTAssertEqual(edit.span, PlanSpan(category: "food", from: "2027-02", through: "2027-04"))
        edit.pick(50_000)
        XCTAssertTrue(edit.edits.isEmpty)
    }

    func testAChangeStartingThereOpensFromThenOn() {
        let changed = plan(["changes": ["food": [["from": "2027-02", "through": .null, "froms": ["2027-02"], "amount": 50_000, "pending": false, "removed": false, "saved": true]]]])
        let edit = PlanMonthEdit(category: groceries, from: "2027-02", through: "2027-02", before: changed)
        XCTAssertTrue(edit.starts)
        XCTAssertEqual(edit.reach, .on)
        XCTAssertFalse(edit.choices.contains { $0.value == 0 }, "a month is left out by snoozing it, not by asking for nothing")
    }

    /// What each month's row says of its snooze: `asleep` months are snoozed, each until the first
    /// month after it that isn't.
    private func sleeping(_ asleep: Set<String>, snoozes: JSON = [:]) -> Plan {
        let months = (0...6).map { i -> JSON in
            let month = Dates.addMonths("2026-12", i), on = asleep.contains(month)
            var row: JSON = ["id": "food", "monthTarget": .int(on ? 0 : 50_000), "hasTarget": true, "snooze": on ? "on" : "can", "snoozed": .bool(on)]
            if on { row["snoozedUntil"] = .string((1...).lazy.map { Dates.addMonths(month, $0) }.first { !asleep.contains($0) } ?? "") }
            return ["month": .string(month), "planned": .bool(i > 0), "expected": [], "ending": [:], "categories": [row]]
        }
        return plan(["months": .array(months), "snoozes": snoozes])
    }

    func testAMonthOrSeveralAreSnoozedAndWoken() {
        let awake = sleeping([]), asleep = sleeping(["2027-02", "2027-03"])
        // This month too, though its target is changed on the Budget page.
        let now = PlanMonthEdit(category: groceries, from: "2026-12", through: "2026-12", before: awake)
        XCTAssertTrue(now.snoozable)
        XCTAssertFalse(now.can)
        let month = PlanMonthEdit(category: groceries, from: "2027-02", through: "2027-02", before: asleep)
        XCTAssertTrue(month.asleep, "nothing to change in a month that asks for nothing")
        XCTAssertFalse(month.snoozable)
        XCTAssertEqual(month.row?.snoozedUntil, "2027-04")
        XCTAssertEqual(month.row?.state, .snoozed)
        XCTAssertEqual(PlanState.snoozed.words(planned: true), String(localized: "Snoozed"), "never No target")
        // Several with one of them awake can still be snoozed together.
        XCTAssertTrue(PlanMonthEdit(category: groceries, from: "2027-02", through: "2027-04", before: asleep).snoozable)
        XCTAssertTrue(PlanMonthEdit(category: groceries, from: "2027-02", through: "2027-03", before: asleep).asleep)
    }

    /// Ending a snooze made here takes it back, rather than adding a change that undoes it; one the
    /// budget has takes a change of its own.
    func testASnoozeMadeHereIsTakenBackAndASavedOneEnded() {
        let planner = Planner(current: "2026-12", start: "2026-01")
        planner.take(saved: loaded(sleeping([])), tried: Loaded())
        planner.open(groceries, from: "2027-02", through: "2027-02")
        planner.snooze("food", from: "2027-02", through: "2027-02", on: true)
        XCTAssertNil(planner.panel, "the square behind shows it, over what's to apply")
        XCTAssertEqual(planner.draft.edits, [.snooze(category: "food", from: "2027-02", through: "2027-02", on: true)])
        planner.snooze("food", from: "2027-02", through: "2027-02", on: false)
        XCTAssertTrue(planner.draft.isEmpty)

        let saved = sleeping(["2027-02"], snoozes: ["food": [["from": "2027-02", "through": "2027-02", "pending": false, "removed": false]]])
        planner.take(saved: loaded(saved, stamp: 2), tried: Loaded())
        planner.snooze("food", from: "2027-02", through: "2027-02", on: false)
        XCTAssertEqual(planner.draft.edits, [.snooze(category: "food", from: "2027-02", through: "2027-02", on: false)])
        planner.snooze("food", from: "2027-02", through: "2027-02", on: true)
        XCTAssertTrue(planner.draft.isEmpty)
        // A step that isn't the whole of it stays: March is woken alone, after two were snoozed.
        planner.snooze("food", from: "2027-02", through: "2027-03", on: true)
        planner.snooze("food", from: "2027-03", through: "2027-03", on: false)
        XCTAssertEqual(planner.draft.steps.count, 2)
    }

    func testAMonthThatHappenedOrATargetThatDoesntAddUpChangesNothing() {
        XCTAssertFalse(PlanMonthEdit(category: groceries, from: "2026-12", through: "2026-12", before: plan()).can)
        var card = groceries
        card["paymentAccountId"] = "visa"
        XCTAssertFalse(PlanMonthEdit(category: card, from: "2027-02", through: "2027-02", before: plan()).can)
        // One that saves up by a date changes from a month on, and never for several, which can only be snoozed.
        let dated = PlanMonthEdit(category: groceries, from: "2027-02", through: "2027-02", before: plan(addsUp: false))
        XCTAssertTrue(dated.can)
        XCTAssertEqual(dated.reach, .on)
        XCTAssertFalse(PlanMonthEdit(category: groceries, from: "2027-02", through: "2027-04", before: plan(addsUp: false)).can)
    }

    func testTheToolsAskForMoreOrSaySoWhereTheyCant() {
        let save = PlanToolEdit(.save, category: "food", before: plan())
        XCTAssertEqual(save.month, "2027-06")
        save.pick(120_000)
        XCTAssertEqual(save.edits, [.raise(category: "food", from: "2027-01", through: "2027-06", extra: 20_000, savesFor: 120_000)])
        let once = PlanToolEdit(.oneOff, category: "food", before: plan(addsUp: false))
        once.pick(10_000)
        XCTAssertTrue(once.edits.isEmpty)
        XCTAssertNotNil(once.refusal)
        // A new target not touched yet follows the month it starts in.
        let versions: JSON = [["from": .null, "target": 50_000, "addsUp": true], ["from": "2027-03", "target": 70_000, "addsUp": true]]
        let change = PlanToolEdit(.change, category: "food", before: plan(versions: versions))
        XCTAssertEqual(change.value, 50_000)
        change.month = "2027-04"
        XCTAssertEqual(change.value, 70_000)
        change.pick(80_000)
        change.month = "2027-01"
        XCTAssertEqual(change.value, 80_000)
    }

    // MARK: The draft

    /// The panel redraws for each choice in it, not only for what's typed.
    func testEveryChoiceInAnEditIsSeenByTheScreen() {
        let month = PlanMonthEdit(category: groceries, from: "2027-02", through: "2027-02", before: plan())
        let income = PlanIncomeEdit(month: "2027-02", plan: plan())
        let tool = PlanToolEdit(.oneOff, category: "food", before: plan())
        func seen(_ read: () -> Void, _ change: () -> Void) -> Bool {
            final class Told: @unchecked Sendable { var told = false }
            let told = Told()
            withObservationTracking(read) { told.told = true }
            change()
            return told.told
        }
        XCTAssertTrue(seen({ _ = month.reach }, { month.reach = .several }))
        XCTAssertTrue(seen({ _ = month.through }, { month.through = "2027-05" }))
        XCTAssertTrue(seen({ _ = income.only }, { income.only.toggle() }))
        XCTAssertTrue(seen({ _ = tool.month }, { tool.month = "2027-06" }))
        XCTAssertTrue(seen({ _ = tool.keypad }, { tool.keypad = true }))
    }

    func testMovingOnKeepsWhatsTypedAndCancelTakesItBack() {
        let planner = Planner(current: "2026-12", start: "2026-01")
        planner.take(saved: loaded(plan()), tried: Loaded())
        planner.open(groceries, from: "2027-02", through: "2027-02")
        guard case .month(let first) = planner.panel else { return XCTFail("no editor") }
        first.pick(60_000)
        planner.attempt(planner.wanted)
        XCTAssertEqual(planner.edits.count, 1)
        XCTAssertTrue(planner.draft.isEmpty, "only tried so far")
        planner.open(groceries, from: "2027-03", through: "2027-03")
        XCTAssertEqual(planner.draft.edits, first.edits)
        guard case .month(let second) = planner.panel else { return XCTFail("no second editor") }
        second.pick(10_000)
        planner.attempt(planner.wanted)
        planner.cancel()
        XCTAssertNil(planner.panel)
        XCTAssertEqual(planner.edits, first.edits)
        let round = planner.round
        planner.takeBack()
        XCTAssertTrue(planner.draft.isEmpty)
        XCTAssertNotEqual(planner.round, round, "another draft's plans never show for the next")
    }

    func testWhatsAppliedGoesOnShowingUntilTheSavedPlanIsReadAgain() {
        let planner = Planner(current: "2026-12", start: "2026-01")
        let old = plan(), changed = plan(target: 60_000)
        planner.take(saved: loaded(old), tried: Loaded())
        planner.add([.target(category: "food", from: "2027-02", through: nil, amount: 60_000)])
        let tried = loaded(TriedPlan(edits: planner.edits, round: planner.round, plan: changed))
        planner.take(saved: loaded(old), tried: tried)
        XCTAssertEqual(planner.plan?.stamp, changed.stamp)
        XCTAssertEqual(planner.original?.stamp, old.stamp)
        XCTAssertTrue(planner.applicable)
        planner.applied()
        planner.take(saved: loaded(old), tried: tried)
        XCTAssertEqual(planner.plan?.stamp, changed.stamp, "the figures from before it don't come back for a moment")
        XCTAssertFalse(planner.fresh)
        let next = plan(target: 60_000)
        planner.take(saved: loaded(next, stamp: 2), tried: tried)
        XCTAssertEqual(planner.plan?.stamp, next.stamp)
        XCTAssertNil(planner.original)
        XCTAssertTrue(planner.fresh)
    }

    func testAMonthDayByDayMovesBetweenAPageAndThePaneBesideIt() {
        let planner = Planner(current: "2026-12", start: "2026-01")
        planner.take(saved: loaded(plan()), tried: Loaded())
        planner.show(days: "2027-01")
        XCTAssertEqual(planner.path, [.days])
        // The phone opens out: the month is beside the calendar, then a page again once it's folded.
        planner.lay(beside: true)
        XCTAssertEqual(planner.path, [])
        XCTAssertEqual(planner.days, "2027-01")
        planner.stepDays(1)
        XCTAssertEqual(planner.days, "2027-02")
        planner.lay(beside: false)
        XCTAssertEqual(planner.path, [.days])
        planner.path = []
        XCTAssertNil(planner.days, "going back from it is being done with it")
        planner.lay(beside: true)
        planner.show(days: "2027-03")
        planner.show(days: "2027-03")
        XCTAssertNil(planner.days, "asked for again, it closes")
    }

    // MARK: The calendar's figures

    func testTheCalendarsSquaresTotalsAndFilters() {
        let budget: JSON = ["categories": [groceries, ["id": "gym", "name": "Gym", "group": "Everyday"]], "assignments": [], "transactions": []]
        let model = CalendarModel(plan: plan(target: 60_000), original: plan(), budget: budget, show: .target, only: .all, keeping: nil)
        XCTAssertEqual(model.groups.map(\.name), ["Everyday"])
        XCTAssertEqual(model.groups[0].rows.map(\.id), ["food"], "only the categories the plan has")
        XCTAssertTrue(model.groups[0].rows[0].cells.allSatisfy { $0.changed && $0.text == "600" })
        XCTAssertEqual(model.counts[.targets], 1)
        XCTAssertEqual(model.counts[.attention], 0)
        XCTAssertEqual(model.totals.first?.cells.first?.text, "600")
        let filtered = CalendarModel(plan: plan(), original: nil, budget: budget, show: .target, only: .attention, keeping: nil)
        XCTAssertTrue(filtered.groups.isEmpty)
        XCTAssertEqual(CalendarModel(plan: plan(), original: nil, budget: budget, show: .target, only: .attention, keeping: "food").groups.count, 1,
                       "the one being changed stays listed")
        // A snoozed month shows the moon, in its own colour, not an amount or No target.
        let asleep = CalendarModel(plan: sleeping(["2027-02"]), original: sleeping([]), budget: budget, show: .target, only: .all, keeping: nil)
        XCTAssertEqual(asleep.groups[0].rows[0].cells.map(\.asleep), [false, false, true, false, false, false, false])
        XCTAssertEqual(asleep.groups[0].rows[0].cells[2].state, .snoozed)
        XCTAssertTrue(asleep.groups[0].rows[0].cells[2].changed)
        XCTAssertTrue(asleep.anySnoozed)
        XCTAssertFalse(model.anySnoozed)
        // Two amounts that read the same in short are told apart.
        XCTAssertEqual(CalendarModel.compact(2_180_000, was: 2_200_000), "21.8K")
        XCTAssertEqual(CalendarModel.compact(2_200_000), "22K")
    }

    // MARK: Day by day

    func testADaysFiguresAddUpFromTodaysBalanceToTheMonthsEnd() {
        var data = ReportForecastData(balances: ReportAmounts(), events: [], recentSpending: 0)
        data.opening = 100_000
        // 30 and 31 December, then January: rent of 80,000 on the 5th, and 100 a day of everyday spending.
        data.line = (0..<33).map { day in 100_000 - Int64(day + 1) * 100 - (day >= 6 ? 80_000 : 0) }
        data.ahead.change = (0..<33).map { -Int64($0 + 1) * 100 }
        data.comingUp = [ReportForecastItem(date: "2027-01-05", amount: -80_000,
                                            event: ReportForecastEvent(date: "2027-01-05", amount: -80_000, payee: "Landlord", accountId: "a"), planned: nil, balance: 0)]
        let days = PlanDays(data, month: "2027-01", today: "2026-12-30", currency: "USD") { _ in nil }
        XCTAssertEqual(days.days.count, 31)
        XCTAssertEqual(days.days[4].items, [PlanDays.Item(label: "Landlord", amount: -80_000, planned: false)])
        XCTAssertEqual(days.days[0].balance, 99_700)
        let tiles: [Int64] = [99_800, 0, 80_000, -3_100, 16_700]
        XCTAssertEqual(days.tiles.map(\.value), tiles.map { money($0, "USD") }, "start, in, out, everyday, end")
        XCTAssertFalse(days.days.contains(where: \.lowest), "its lowest is the month's end")
        XCTAssertEqual(days.below, 0)
    }

    // MARK: Through the engine

    func testAChangeIsPreviewedAppliedAndUndoneInOneStep() async throws {
        let store = BudgetStore(repository: try await TestLibrary.repository())
        store.createBudget(name: "Planner", currency: "USD", sample: true)
        await withCheckedContinuation { done in store.afterPending { done.resume() } }
        let current = Dates.currentMonth, next = Dates.addMonths(current, 1), after = Dates.addMonths(current, 2)
        let category = try XCTUnwrap(store.budget?.rows("categories").first { TargetChanges.ordinary($0) && $0.long("target") > 0 })
        let id = category.text("id")
        let saved = try await store.plan(from: current, to: Dates.addMonths(current, 6))
        XCTAssertTrue(saved.steps.isEmpty)
        let was = try XCTUnwrap(saved.target(id, next)).amount

        let edits: [PlanEdit] = [.target(category: id, from: next, through: next, amount: was + 10_000)]
        let tried = try await store.plan(from: current, to: Dates.addMonths(current, 6), edits: edits.map(\.json))
        XCTAssertEqual(tried.row(id, next)?.target, was + 10_000)
        XCTAssertEqual(tried.row(id, after)?.target, saved.row(id, after)?.target)
        XCTAssertEqual(tried.changes[id]?.map(\.when), [Plan.only(Dates.monthLabel(next))])
        XCTAssertEqual(tried.changes[id]?.first?.pending, true)

        try await store.committing(tried.steps.map { ($0.text("method"), $0["params"]) })
        let applied = try await store.plan(from: current, to: Dates.addMonths(current, 6))
        XCTAssertEqual(applied.row(id, next)?.target, was + 10_000)
        XCTAssertEqual(applied.changes[id]?.first?.saved, true)

        // The days ahead, of the budget with a change not applied yet in it.
        let days = try await store.forecastDays(from: nil, through: Dates.monthBounds(next).1, steps: tried.steps)
        XCTAssertFalse(days.line.isEmpty)

        store.undo()
        await withCheckedContinuation { done in store.afterPending { done.resume() } }
        let undone = try await store.plan(from: current, to: Dates.addMonths(current, 6))
        XCTAssertEqual(undone.row(id, next)?.target, saved.row(id, next)?.target)
        XCTAssertEqual(undone.changes[id] ?? [], saved.changes[id] ?? [])

        // Snoozed next month: its target asks for nothing then, and goes on the month after.
        let asleep = try await store.plan(from: current, to: after, edits: [PlanEdit.snooze(category: id, from: next, through: next, on: true).json])
        XCTAssertEqual(asleep.row(id, next)?.snoozedUntil, after)
        XCTAssertEqual(asleep.row(id, next)?.target, 0)
        XCTAssertEqual(asleep.row(id, after)?.target, saved.row(id, after)?.target)
        XCTAssertEqual(asleep.snoozes[id]?.map(\.when), [Plan.only(Dates.monthLabel(next))])
        XCTAssertEqual(asleep.snoozes[id]?.first?.pending, true)
        try await store.committing(asleep.steps.map { ($0.text("method"), $0["params"]) })
        let slept = try await store.plan(from: current, to: after)
        XCTAssertEqual(slept.row(id, next)?.snooze, true)
        XCTAssertEqual(slept.snoozes[id]?.first?.pending, false)

        // This month from its own button, and back again.
        func row() -> JSON? { store.summary?.rows("categories").first { $0.text("id") == id } }
        XCTAssertEqual(Snooze.isOn(row()), false)
        Snooze.toggle(store, category: category, row: row())
        await withCheckedContinuation { done in store.afterPending { done.resume() } }
        XCTAssertEqual(Snooze.isOn(row()), true)
        XCTAssertEqual(row()?.text("snoozedUntil"), after, "next month is snoozed too")
        Snooze.toggle(store, category: category, row: row())
        await withCheckedContinuation { done in store.afterPending { done.resume() } }
        XCTAssertEqual(Snooze.isOn(row()), false)

        // Expected income, saved at once.
        let income = try await store.plan(from: current, to: next, edits: [PlanEdit.income(month: next, amount: 500_000, only: true)])
        try await store.committing(income.steps.map { ($0.text("method"), $0["params"]) })
        let expected = try await store.plan(from: current, to: after)
        XCTAssertEqual(expected.month(next)?.income, 500_000)
        XCTAssertNotNil(expected.change(nil, startingIn: next))
    }
}
