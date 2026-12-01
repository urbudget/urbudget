import XCTest
@testable import UrBudget

/// The guide for people new to the method (Guide.swift): what the app keeps and decides itself, and
/// the engine's cards and tips as the app reads them.
final class GuideTests: XCTestCase {
    func testSeenTipsAreReadAndKeptCommaSeparated() {
        XCTAssertEqual(Guide.seen(nil), [])
        XCTAssertEqual(Guide.seen(""), [])
        XCTAssertEqual(Guide.seen("welcome"), ["welcome"])
        // Spaces, empty parts and repeats from a hand edit or an old copy don't count twice.
        XCTAssertEqual(Guide.seen(" welcome, ,overspent,welcome,"), ["welcome", "overspent"])

        XCTAssertEqual(Guide.marking("welcome", seen: nil), "welcome")
        XCTAssertEqual(Guide.marking("overspent", seen: "welcome"), "welcome,overspent")
        XCTAssertEqual(Guide.marking("welcome", seen: "welcome,overspent"), "welcome,overspent")
        XCTAssertEqual(Guide.marking("", seen: "welcome"), "welcome")
    }

    func testTipsAreOnUnlessSwitchedOff() {
        XCTAssertTrue(Guide.tipsOn(nil))
        XCTAssertTrue(Guide.tipsOn(""))
        XCTAssertTrue(Guide.tipsOn("on"))
        XCTAssertFalse(Guide.tipsOn("off"))
    }

    func testTipsShowOnTodaysMonthWithTheSwitchOn() {
        XCTAssertTrue(Guide.asksForTip(month: "2026-12", currentMonth: "2026-12", tipsOn: true))
        XCTAssertFalse(Guide.asksForTip(month: "2026-11", currentMonth: "2026-12", tipsOn: true))
        XCTAssertFalse(Guide.asksForTip(month: "2027-01", currentMonth: "2026-12", tipsOn: true))
        XCTAssertFalse(Guide.asksForTip(month: "2026-12", currentMonth: "2026-12", tipsOn: false))
    }

    /// The getting-started steps teach the rest by doing them: only the welcome shows beside them.
    func testOnlyTheWelcomeShowsBesideTheGettingStartedSteps() {
        for id in ["welcome", "overspent", "newMonth", "income", "card", "allAssigned"] {
            XCTAssertTrue(Guide.shows(id, checklist: false), id)
            XCTAssertEqual(Guide.shows(id, checklist: true), id == "welcome", id)
        }
    }

    func testTheAppFillsInTheAmountAndTheMonth() {
        XCTAssertEqual(Guide.filled("{amount} is waiting for a job.", amount: "1,200.00 SAR", month: nil), "1,200.00 SAR is waiting for a job.")
        XCTAssertEqual(Guide.filled("It's {month}. Now give this month's money its jobs.", amount: nil, month: "December"),
                       "It's December. Now give this month's money its jobs.")
        XCTAssertEqual(Guide.filled("Food is {amount} over. {amount}", amount: "5.00", month: "December"), "Food is 5.00 over. 5.00")
        XCTAssertEqual(Guide.filled("No markers here.", amount: "5.00", month: "December"), "No markers here.")
    }

    func testTheTourKeepsTheStopsOnScreenInOrder() {
        let screen = CGRect(x: 0, y: 59, width: 402, height: 815)
        var frames: [GuideStop: CGRect] = [
            .month: CGRect(x: 140, y: 70, width: 120, height: 30),
            .add: CGRect(x: 250, y: 740, width: 136, height: 48),
            .available: CGRect(x: 300, y: 400, width: 80, height: 30),
            .assigned: CGRect(x: 220, y: 400, width: 60, height: 30),
            .unassigned: CGRect(x: 16, y: 120, width: 370, height: 80),
        ]
        XCTAssertEqual(Guide.keptStops(frames, visible: screen), [.unassigned, .assigned, .available, .add, .month])
        // No categories yet: their two stops are left out.
        frames[.assigned] = nil
        frames[.available] = nil
        XCTAssertEqual(Guide.keptStops(frames, visible: screen), [.unassigned, .add, .month])
        // A control scrolled mostly out of view, or not laid out, is left out too.
        frames[.unassigned] = CGRect(x: 16, y: 0, width: 370, height: 80)
        frames[.add] = .zero
        XCTAssertEqual(Guide.keptStops(frames, visible: screen), [.month])
        XCTAssertEqual(Guide.keptStops([:], visible: screen), [])
    }

    /// The phones open only urbudget.app's pages made for them (no site navigation or checkout).
    func testTipsOpenOnlyThePagesMadeForTheApp() {
        XCTAssertEqual(Guide.sitePath(AppGuide.path), AppGuide.path)
        XCTAssertEqual(Guide.sitePath("/guides/credit-cards/"), AppGuide.path)
        XCTAssertEqual(Guide.sitePath("/pricing/"), AppGuide.path)
        XCTAssertEqual(Guide.sitePath(nil), AppGuide.path)
    }

    func testTipsAreReadFromTheEnginesReply() throws {
        XCTAssertNil(Guide.tip(.null))
        let reply = try JSON.parse("""
        {"id":"overspent","title":"Overspending happens","text":"Food is {amount} over.","action":{"kind":"cover","label":"Cover it"},
         "amount":5000,"categoryId":"food"}
        """)
        let tip = try XCTUnwrap(Guide.tip(reply))
        XCTAssertEqual(tip.id, "overspent")
        XCTAssertEqual(tip.action, GuideTip.Action(kind: "cover", label: "Cover it"))
        XCTAssertNil(tip.other)
        XCTAssertEqual(tip.amount, 5000)
        XCTAssertEqual(tip.categoryId, "food")
        XCTAssertNil(tip.path)
        let params = Guide.tipParams(month: "2026-12", today: "2026-12-01", seen: ["welcome"])
        XCTAssertEqual(params.text("month"), "2026-12")
        XCTAssertEqual(params.text("today"), "2026-12-01")
        XCTAssertEqual(params["seen"].array.map(\.string), ["welcome"])
    }

    /// The engine's five cards (guide.rs), with the example the app draws on each.
    func testTheLessonIsTheEnginesFiveCards() throws {
        let cards = Guide.lesson()
        XCTAssertEqual(cards.map(\.id), ["have", "jobs", "bend", "ahead", "again"])
        XCTAssertTrue(cards.allSatisfy { !$0.title.isEmpty && !$0.text.isEmpty && !$0.rows.isEmpty && $0.total != nil })
        XCTAssertEqual(cards[0].total?.amount, 100_000)
        XCTAssertEqual(cards[0].total?.tone, "positive")
        // Money moved from one category to cover another: drawn as before → after.
        XCTAssertEqual(cards[2].rows.map(\.before), [-4_000, 15_000])
        XCTAssertEqual(cards[2].rows.map(\.amount), [0, 11_000])
        XCTAssertNil(cards[0].rows[0].before)
        XCTAssertEqual(cards[4].total?.tone, "attention")
    }

    /// The sample budget is new, so it starts at the welcome, which offers the lesson and the tour;
    /// once that's seen, its overspent category's tip names the category to cover.
    func testTheSampleBudgetStartsAtTheWelcomeTip() throws {
        let today = Dates.today
        let month = Dates.currentMonth
        let budget = try NativeCore.engine("sampleBudget", params: ["name": "Sample", "currency": "USD", "month": .string(month), "today": .string(today)])
        let welcome = try XCTUnwrap(Guide.tip(try NativeCore.engine("guideTip", budget: budget, params: Guide.tipParams(month: month, today: today, seen: []))))
        XCTAssertEqual(welcome.id, "welcome")
        XCTAssertEqual(welcome.action.kind, "lesson")
        XCTAssertEqual(welcome.other?.kind, "tour")
        let next = try NativeCore.engine("guideTip", budget: budget, params: Guide.tipParams(month: month, today: today, seen: ["welcome"]))
        if let tip = Guide.tip(next), tip.id == "overspent" {
            XCTAssertEqual(tip.action.kind, "cover")
            XCTAssertNotNil(budget.row("categories", id: tip.categoryId ?? ""))
            XCTAssertTrue(tip.text.contains("{amount}"), tip.text)
            XCTAssertGreaterThan(tip.amount ?? 0, 0)
        }
    }
}
