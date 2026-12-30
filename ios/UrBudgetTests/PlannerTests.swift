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

    // MARK: A phone's

    func testAMonthDayByDayStaysOpenFromAPhoneToAWideWindowAndBack() {
        let planner = Planner(current: "2026-12", start: "2026-01")
        planner.take(saved: loaded(plan()), tried: Loaded())
        planner.show(days: "2027-01")
        planner.stepDays(1)
        XCTAssertEqual(planner.days, "2027-02")
        planner.lay(pocket: true)
        XCTAssertEqual(planner.at, "2027-02", "the phone is on the month that was beside the grid")
        XCTAssertTrue(planner.byDay)
        XCTAssertNil(planner.days)
        XCTAssertEqual(planner.asked.from, "2027-01")
        XCTAssertEqual(planner.asked.to, "2027-12", "the next twelve months, whatever the grid was on")
        planner.at = "2027-04"
        planner.lay(pocket: false)
        XCTAssertEqual(planner.days, "2027-04")
        planner.show(days: "2027-04")
        XCTAssertNil(planner.days, "asked for again, it closes")
        // A month that's over isn't one a phone shows.
        planner.show(days: "2026-10")
        planner.lay(pocket: true)
        XCTAssertNil(planner.at)
    }

    func testAPhonesChangeIsSavedByItsOwnButtonAlone() {
        let planner = Planner(current: "2026-12", start: "2026-01")
        planner.lay(pocket: true)
        planner.take(saved: loaded(plan()), tried: Loaded())
        planner.open(groceries, from: "2027-02", through: "2027-02")
        XCTAssertEqual(planner.at, "2027-02", "the page is on the month being changed")
        planner.panel?.amount.pick(60_000)
        // On to another month: what was typed isn't saved, or kept for later.
        planner.open(groceries, from: "2027-03", through: "2027-03")
        XCTAssertTrue(planner.draft.isEmpty)
        XCTAssertFalse(planner.ready)
        planner.panel?.amount.pick(60_000)
        planner.keep()
        XCTAssertNil(planner.panel)
        XCTAssertEqual(planner.draft.edits, [.target(category: "food", from: "2027-03", through: "2027-03", amount: 60_000)])
        XCTAssertFalse(planner.ready, "not until the plan with it is worked out")
        let tried = loaded(TriedPlan(edits: planner.edits, round: planner.round, plan: plan(target: 60_000)))
        planner.take(saved: loaded(plan()), tried: tried)
        XCTAssertTrue(planner.ready)
        planner.applied()
        XCTAssertFalse(planner.ready)
        XCTAssertTrue(planner.draft.isEmpty)
    }

    /// Typing is usually worked out by the time Save is tapped. The same edits, now kept, ask for no other
    /// plan, so nothing more is read: they're saved with the one there is.
    func testAChangeAlreadyWorkedOutIsSavedWithNothingMoreToRead() {
        for pocket in [true, false] {
            let planner = Planner(current: "2026-12", start: "2026-01")
            planner.lay(pocket: pocket)
            planner.take(saved: loaded(plan()), tried: Loaded())
            planner.open(groceries, from: "2027-03", through: "2027-03")
            planner.panel?.amount.pick(60_000)
            planner.attempt(planner.wanted)
            let changed = plan(target: 60_000)
            planner.take(saved: loaded(plan()), tried: loaded(TriedPlan(edits: planner.edits, round: planner.round, plan: changed)))
            XCTAssertFalse(planner.applicable, "it's only being tried")
            planner.keep()
            XCTAssertTrue(planner.applicable)
            XCTAssertEqual(planner.ready, pocket)
            XCTAssertEqual(planner.steady?.stamp, changed.stamp, "what's saved is the plan with it")
        }
    }

    func testGoingToAMonthTakesACategorysEditorAlongAndClosesAnyOther() {
        let planner = Planner(current: "2026-12", start: "2026-01")
        planner.lay(pocket: true)
        planner.take(saved: loaded(plan()), tried: Loaded())
        let food = { (id: String) in id == "food" ? self.groceries : nil }
        planner.open(groceries, from: "2027-02", through: "2027-02")
        planner.go(to: "2027-04", category: food)
        XCTAssertEqual(planner.at, "2027-04")
        guard case .month(let edit) = planner.panel else { return XCTFail("the category's editor went along") }
        XCTAssertEqual(edit.from, "2027-04")
        planner.openIncome("2027-04")
        planner.go(to: "2027-05", category: food)
        XCTAssertEqual(planner.at, "2027-05")
        XCTAssertNil(planner.panel, "April's income isn't May's")
        // From a category's own page, beside the year, to the month.
        planner.path = [.category("food")]
        planner.go(to: "2027-05", category: food)
        XCTAssertNil(planner.page)
    }

    func testAFingerSlidingAlongTheBarsSaysSoUntilItsLetGo() {
        let planner = Planner(current: "2026-12", start: "2026-01")
        planner.lay(pocket: true)
        planner.take(saved: loaded(plan()), tried: Loaded())
        let none = { (_: String) -> JSON? in nil }
        planner.go(to: "2027-02", sliding: true, category: none)
        planner.go(to: "2027-04", sliding: true, category: none)
        XCTAssertEqual(planner.at, "2027-04")
        XCTAssertTrue(planner.sliding, "the page waits for it to rest")
        planner.go(to: "2027-04", category: none)
        XCTAssertFalse(planner.sliding, "let go on the month it's on, the page shows it at once")
        XCTAssertEqual(planner.at, "2027-04")
        planner.turn(to: nil)
        XCTAssertNil(planner.at)
    }

    func testAPhonesEditorOpensWithTheKeypadWhereNothingIsTypedYet() {
        let planner = Planner(current: "2026-12", start: "2026-01")
        planner.lay(pocket: true)
        planner.take(saved: loaded(plan()), tried: Loaded())
        planner.open(.save, category: "")
        XCTAssertEqual(planner.panel?.amount.keypad, true)
        planner.openIncome("2027-02")
        guard case .income(let edit) = planner.panel else { return XCTFail("the income is open") }
        XCTAssertEqual(edit.keypad, edit.was == nil)
        planner.open(groceries, from: "2027-02", through: "2027-02")
        XCTAssertEqual(planner.panel?.amount.keypad, false, "a category's target is there to look at first")
    }

    func testAWideWindowsDraftIsntSavedByFoldingThePhone() {
        let planner = Planner(current: "2026-12", start: "2026-01")
        planner.take(saved: loaded(plan()), tried: Loaded())
        planner.add([.target(category: "food", from: "2027-02", through: nil, amount: 60_000)])
        planner.lay(pocket: true)
        planner.snooze("food", from: "2027-04", through: "2027-04", on: true)
        let tried = loaded(TriedPlan(edits: planner.edits, round: planner.round, plan: plan(target: 60_000)))
        planner.take(saved: loaded(plan()), tried: tried)
        XCTAssertTrue(planner.applicable)
        XCTAssertFalse(planner.ready, "it waits for Apply, with what was added to it")
    }

    /// What's over a month gets smaller as its list goes up, whole again at its start, and stands the same over the next one.
    func testTheHeadFoldsAsItsPageScrollsAndTheNextPageTakesItAsItIs() async throws {
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 390, height: 600))
        func list(_ tall: CGFloat) -> UIScrollView {
            let list = UIScrollView(frame: CGRect(x: 0, y: 0, width: 390, height: 600))
            list.contentSize = CGSize(width: 390, height: tall)
            window.addSubview(list)
            return list
        }
        let head = FoldingHead(), january = list(2000), february = list(2000), short = list(500)
        head.measured(.room, 60); head.measured(.title, 30); head.measured(.rest, 20); head.measured(.caption, 24); head.measured(.bars, 118)
        // The sentence but its first line, small; the caption; and most of the bars.
        let saves = 60 - 30 * FoldingHead.title + 24 + 118 - FoldingHead.bars
        XCTAssertEqual(head.saves, saves, accuracy: 0.01)
        head.stands(270)
        try await Task.sleep(for: .milliseconds(20))
        XCTAssertEqual(head.least, 270 - saves, accuracy: 0.51)
        head.show("2027-01")
        head.put("2027-01", january); head.put("2027-02", february); head.put("year", short)
        try await Task.sleep(for: .milliseconds(20))
        XCTAssertEqual(head.amount, 0)

        january.contentOffset.y = saves / 2
        XCTAssertEqual(head.amount, 0.5, accuracy: 0.01)
        XCTAssertFalse(head.over)
        january.contentOffset.y = saves + 300
        XCTAssertEqual(head.amount, 1)
        XCTAssertTrue(head.over)

        // Once it's still, the page beside it starts right under the small head.
        try await Task.sleep(for: .milliseconds(400))
        XCTAssertEqual(february.contentOffset.y, saves, accuracy: 1)
        head.show("2027-02")
        XCTAssertEqual(head.amount, 1, accuracy: 0.01)
        XCTAssertFalse(head.over)
        // One with nothing to scroll has it whole.
        head.show("year")
        XCTAssertEqual(head.amount, 0)
        head.show("2027-02")
        february.contentOffset.y = 0
        XCTAssertEqual(head.amount, 0)
    }

    func testHowAWindowIsLaidOut() {
        XCTAssertEqual(PlanLayout.of(span: WindowSpan(width: 402), fold: FoldState()), .page)
        guard case .grid = PlanLayout.of(span: WindowSpan(width: 1210), fold: FoldState()) else { return XCTFail("an iPad has the grid") }
        // An open fold has a side each for the year and the month: half open at its hinge, flat at its crease.
        let window = CGSize(width: 951, height: 669)
        let half = FoldState(division: CGRect(x: 463.5, y: 0, width: 24, height: 669), window: window, posture: .halfOpen)
        XCTAssertEqual(PlanLayout.of(span: WindowSpan(width: 951), fold: half), .sides(WideLayout.Split(list: 463.5, gap: 24, hinge: true)))
        let flat = FoldState(crease: CGRect(x: 463.5, y: 0, width: 24, height: 669), window: window)
        XCTAssertEqual(PlanLayout.of(span: WindowSpan(width: 951), fold: flat), .sides(WideLayout.Split(list: 475.5)))
        // Standing on a table: one page, the bars over the fold.
        let table = FoldState(division: CGRect(x: 0, y: 463.5, width: 669, height: 24), window: CGSize(width: 669, height: 951), posture: .halfOpen)
        XCTAssertEqual(PlanLayout.of(span: WindowSpan(width: 669), fold: table), .page)
    }

    /// The outlook with one month in it, as the engine says it.
    private func outlook(_ verdict: String, month: JSON = [:], shorts: JSON = [], of at: JSON = .null) -> Plan {
        var row: JSON = ["month": "2027-03", "verdict": .string(verdict), "planned": 330_000, "income": 400_000, "left": 70_000, "notes": []]
        for (key, value) in month.object { row[key] = value }
        return plan(["outlook": ["verdict": .string(verdict), "month": at, "shorts": shorts, "usual": ["planned": 330_000, "income": 400_000, "left": 70_000], "months": [row]]])
    }

    func testHowTheMonthsStandIsSaidInASentence() {
        func say(_ plan: Plan, _ month: String? = nil) -> PlanSay { PlanSay(plan, month: month, currency: "USD") { _ in "Car insurance" } }
        let empty = outlook("nothing")
        XCTAssertEqual(say(empty, "2027-03"), say(empty, "2027-04"))
        let short: JSON = [["categoryId": "car", "month": "2027-03", "amount": 94_000, "from": "2027-01", "perMonth": 15_700, "bill": ["date": "2027-03-14", "amount": 190_000]]]
        let runs = outlook("short", shorts: short, of: "2027-03")
        XCTAssertEqual(say(runs).title, "Car insurance runs short in March")
        XCTAssertEqual(say(runs, "2027-03").title, "Car insurance is $940 short")
        XCTAssertEqual(say(runs).detail, "Its $1,900 bill is due \(Dates.dayAndMonth("2027-03-14") ?? ""). $157 more a month covers it.")
        XCTAssertEqual(say(runs).act, .cover(runs.outlook.shorts[0]))
        let never: JSON = [["categoryId": "car", "month": "2027-03", "amount": 94_000, "from": "2027-01", "perMonth": 0]]
        XCTAssertNil(say(outlook("short", shorts: never)).act, "nothing even covers it, so there's nothing to press")

        XCTAssertEqual(say(outlook("runsOut", of: "2027-03")).title, "Money runs out in March")
        XCTAssertEqual(say(outlook("covered")).title, "You're covered through March")
        XCTAssertEqual(say(outlook("over", month: ["left": -25_050]), "2027-03").title, "March goes over by $250.50")
        XCTAssertEqual(say(outlook("noIncome")).act, .income)
        XCTAssertEqual(say(outlook("noIncome"), "2027-03").title, "March asks for $3,300")
        XCTAssertEqual(say(plan()).title, "Nothing is planned yet")
        XCTAssertEqual(say(outlook("covered"), "2027-03").detail, "Nothing out of the ordinary.")
        let notes: JSON = [["kind": "onward", "categoryId": "car", "amount": 330_000, "was": 300_000, "told": true, "payee": ""], ["kind": "once", "amount": 100_000, "told": false, "payee": ""]]
        XCTAssertEqual(say(outlook("covered", month: ["notes": notes]), "2027-03").detail, "Income +$1,000 and Car insurance $3,300", "what begins that month comes before what goes on")
    }

    func testRoundAmountsAreShortInSentencesAndOverBars() {
        XCTAssertEqual(Money.trimmed(405_000, currency: "USD"), "$4,050")
        XCTAssertEqual(Money.trimmed(405_050, currency: "USD"), "$4,050.50")
        XCTAssertEqual(PlanBar.label(405_049, "USD"), "4,050")
        XCTAssertEqual(PlanBar.label(-50_000, "USD"), "-500")
        XCTAssertEqual(PlanBar.label(2_200_000, "USD"), ReportMath.compactMoney(2_200_000))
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
        data.ahead.incomeSource = "expected"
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

    func testAMonthNothingComesInToHasNoBalanceToFall() {
        func days(_ month: String, pay: Bool = false, _ ahead: (inout ReportForecastAhead) -> Void = { _ in }) -> PlanDays {
            var data = ReportForecastData(balances: ReportAmounts(), events: [], recentSpending: 0)
            data.opening = 100_000
            data.line = (0..<42).map { 100_000 - Int64($0) * 5_000 }
            data.ahead.change = (0..<42).map { -Int64($0) * 5_000 }
            ahead(&data.ahead)
            func item(_ date: String, _ amount: Int64, _ payee: String) -> ReportForecastItem {
                ReportForecastItem(date: date, amount: amount, event: ReportForecastEvent(date: date, amount: amount, payee: payee, accountId: "a"), planned: nil, balance: 0)
            }
            data.comingUp = (pay ? [item("2026-12-28", 300_000, "Work")] : []) + [item("2027-01-05", -10_000, "Landlord")]
            return PlanDays(data, month: month, today: "2026-12-22", currency: "USD") { _ in nil }
        }
        let january = days("2027-01")
        XCTAssertTrue(january.noIncome)
        XCTAssertTrue(january.days.allSatisfy { $0.balance == nil && !$0.lowest })
        XCTAssertEqual(january.below, 0)
        XCTAssertEqual(january.days[4].items.map(\.label), ["Landlord"], "what goes out is still there")
        XCTAssertEqual(january.tiles.map(\.label), ["Known Cash In", "Known Cash Out", "Everyday spending"], "and nothing says what's left of it")
        // This month starts from what's in the accounts.
        let december = days("2026-12")
        XCTAssertTrue(december.noIncome)
        XCTAssertEqual(december.days[21].balance, 100_000)
        XCTAssertEqual(december.days[30].balance, 55_000)
        // A figure typed (0 too), what came in lately or something scheduled is income to count on.
        for some in [days("2027-01") { $0.incomeSource = "expected" }, days("2027-01") { $0.incomeSource = "history"; $0.incomeMonthly = 300_000 },
                     days("2027-01") { $0.income = 300_000 }, days("2027-01", pay: true)] {
            XCTAssertFalse(some.noIncome)
            XCTAssertEqual(some.days[0].balance, 50_000)
        }
        XCTAssertTrue(days("2027-01") { $0.incomeSource = "history" }.noIncome, "none came in over the last months either")
        // Income with no payday is in what's spread over the days, and said to be.
        XCTAssertEqual(days("2027-01") { $0.income = 300_000 }.spreadLabel, "Expected income less everyday spending")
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
        XCTAssertEqual(saved.outlook.months.map(\.month), (1...6).map { Dates.addMonths(current, $0) }, "how each later month stands")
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
        let income = try await store.plan(from: current, to: next, edits: [PlanEdit.income(month: next, amount: 500_000, only: true).json])
        try await store.committing(income.steps.map { ($0.text("method"), $0["params"]) })
        let expected = try await store.plan(from: current, to: after)
        XCTAssertEqual(expected.month(next)?.income, 500_000)
        XCTAssertNotNil(expected.change(nil, startingIn: next))
    }
}
