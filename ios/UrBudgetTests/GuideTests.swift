import XCTest
import UserNotifications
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

    /// What `Guide.phrase` makes of a sentence: its text, and the parts in bold.
    private func filled(_ text: String, amounts: [Int64] = [], months: [String] = [], shown: String? = nil) -> (text: String, bold: [String]) {
        let phrase = Guide.phrase(text, amounts: amounts, months: months, shown: shown,
                                  money: { String(format: "%.2f", Double($0) / 100) }, monthName: { "<\($0)>" })
        let bold = phrase.runs.filter { $0.inlinePresentationIntent == .stronglyEmphasized }.map { String(phrase[$0.range].characters) }
        return (String(phrase.characters), bold)
    }

    /// Amounts in the budget's money, in bold; months as names; a tip's lone {month} is the month shown.
    func testTheAppFillsInAmountsAndMonths() {
        XCTAssertEqual(filled("{amount} is waiting for a job.", amounts: [120_000]).text, "1200.00 is waiting for a job.")
        XCTAssertEqual(filled("{amount} is waiting for a job.", amounts: [120_000]).bold, ["1200.00"])
        let three = filled("{category} has {amount} scheduled and {amount2} set aside. Assign the other {amount3}.", amounts: [150_000, 90_000, 60_000])
        XCTAssertEqual(three.text, "{category} has 1500.00 scheduled and 900.00 set aside. Assign the other 600.00.")
        XCTAssertEqual(three.bold, ["1500.00", "900.00", "600.00"])
        let summary = filled("In {month} you planned {amount}, spent {amount2} and carried {amount3} into {month2}.",
                             amounts: [240_000, 187_040, 52_960], months: ["2026-10", "2026-11"])
        XCTAssertEqual(summary.text, "In <2026-10> you planned 2400.00, spent 1870.40 and carried 529.60 into <2026-11>.")
        XCTAssertEqual(summary.bold.count, 3)
        // A tip's {month} with no months is the month shown; with none shown it stays as it was.
        XCTAssertEqual(filled("It's {month}.", shown: "2026-12").text, "It's <2026-12>.")
        XCTAssertEqual(filled("It's {month}.").text, "It's {month}.")
        // The same amount twice, a placeholder with nothing for it, and none at all.
        XCTAssertEqual(filled("Food is {amount} over. {amount}", amounts: [500]).text, "Food is 5.00 over. 5.00")
        XCTAssertEqual(filled("{amount2} and {amount3}", amounts: [500]).text, "{amount2} and {amount3}")
        XCTAssertEqual(filled("No markers here.", amounts: [500], months: ["2026-12"]).text, "No markers here.")
        XCTAssertEqual(filled("An open { brace", amounts: [500]).text, "An open { brace")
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
        XCTAssertEqual(tip.amounts, [5000])
        XCTAssertEqual(tip.categoryId, "food")
        XCTAssertNil(tip.path)
        // Part two's tips: several amounts, months, an account and a lesson.
        let later = try XCTUnwrap(Guide.tip(try JSON.parse("""
        {"id":"billSoon","title":"A bill on the way","text":"{amount} {amount2} {amount3}","action":{"kind":"fund","label":"Assign"},
         "amount":150000,"amounts":[150000,90000,60000],"months":["2026-12"],"categoryId":"rent","accountId":"cash","lesson":"future"}
        """)))
        XCTAssertEqual(later.amounts, [150_000, 90_000, 60_000])
        XCTAssertEqual(later.months, ["2026-12"])
        XCTAssertEqual(later.accountId, "cash")
        XCTAssertEqual(later.lesson, "future")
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

    // MARK: Part two (learn-the-method-2.md)

    func testListsAreKeptOnTheDevice() {
        let defaults = UserDefaults(suiteName: "GuideTests.lists")!
        defaults.removePersistentDomain(forName: "GuideTests.lists")
        Guide.mark("minute", in: Guide.lessonsKey, defaults: defaults)
        Guide.mark("numbers", in: Guide.lessonsKey, defaults: defaults)
        Guide.mark("minute", in: Guide.lessonsKey, defaults: defaults)
        XCTAssertEqual(defaults.string(forKey: Guide.lessonsKey), "minute,numbers")
        // The first month is kept for each budget, on keys of its own.
        XCTAssertEqual(Guide.milestonesKey("abc"), "guide.milestones.abc")
        XCTAssertEqual(Guide.ticksKey("abc"), "guide.ticks.abc")
        XCTAssertEqual(Guide.journeyHiddenKey("abc"), "guide.journeyHidden.abc")
        XCTAssertNotEqual(Guide.ticksKey("abc"), Guide.ticksKey("def"))
        XCTAssertEqual([Guide.seenKey, Guide.lessonsKey, Guide.practiceKey, Guide.practiceFromKey, Guide.tasksKey, Guide.reminderKey],
                       ["guide.seen", "guide.lessons", "guide.practice", "guide.practiceFrom", "guide.tasks", "guide.reminder"])
        defaults.removePersistentDomain(forName: "GuideTests.lists")
    }

    private func milestones(_ done: [Bool]) -> GuideJourney {
        let ids = ["accounts", "assigned", "spending", "bent", "second"]
        return GuideJourney(milestones: zip(ids, done).map { GuideMilestone(id: $0, title: $0, text: "", done: $1) })
    }

    /// A milestone done once stays done, even when the budget no longer shows it (money spent after
    /// Unassigned reached 0).
    func testMilestonesStayDoneOnceDone() {
        let first = Guide.sticky(milestones([true, true, false, false, false]), done: nil)
        XCTAssertEqual(first.stored, "accounts,assigned")
        XCTAssertEqual(first.journey.doneCount, 2)
        // Unassigned isn't 0 any more, and the plan bent.
        let later = Guide.sticky(milestones([true, false, false, true, false]), done: first.stored)
        XCTAssertEqual(later.journey.milestones.map(\.done), [true, true, false, true, false])
        XCTAssertEqual(later.stored, "accounts,assigned,bent")
        XCTAssertEqual(Guide.nextMilestone(later.journey)?.id, "spending")
        XCTAssertTrue(Guide.offersCheckin(later.journey))
        XCTAssertFalse(Guide.offersCheckin(milestones([true, false, false, false, false])))
        let all = Guide.sticky(milestones([false, false, true, false, true]), done: later.stored)
        XCTAssertNil(Guide.nextMilestone(all.journey))
        XCTAssertEqual(all.journey.doneCount, 5)
    }

    func testPracticeTasksGoInOrderAndStayDone() {
        let order = ["assignAll", "cover", "cardBuy", "cardPay"]
        XCTAssertEqual(Guide.currentTask(order, done: [], picked: nil), "assignAll")
        XCTAssertEqual(Guide.currentTask(order, done: ["assignAll"], picked: nil), "cover")
        // A picked task stays on show, done or not, until another is picked.
        XCTAssertEqual(Guide.currentTask(order, done: ["assignAll"], picked: "assignAll"), "assignAll")
        XCTAssertEqual(Guide.currentTask(order, done: [], picked: "gone"), "assignAll")
        XCTAssertEqual(Guide.currentTask(order, done: order, picked: nil), "cardPay")
        XCTAssertEqual(Guide.currentTask([], done: [], picked: nil), nil)
        // Next goes on to the next not done, round to the start.
        XCTAssertEqual(Guide.nextTask(after: "cover", order, done: ["cover"]), "cardBuy")
        XCTAssertEqual(Guide.nextTask(after: "cardPay", order, done: ["cardPay", "cardBuy"]), "assignAll")
        XCTAssertEqual(Guide.nextTask(after: "cover", order, done: ["assignAll", "cover", "cardBuy"]), "cardPay")
        XCTAssertNil(Guide.nextTask(after: "cover", order, done: order))
    }

    func testThePracticeBudgetIsKnownAndNeverOfferedToSync() throws {
        XCTAssertTrue(GuidePractice.isPractice(["practice": [:]]))
        XCTAssertFalse(GuidePractice.isPractice(["sample": [:]]))
        XCTAssertFalse(GuidePractice.isPractice(nil))
        let defaults = UserDefaults(suiteName: "GuideTests.practice")!
        defaults.set("budget-7", forKey: Guide.practiceKey)
        XCTAssertTrue(GuidePractice.isPractice(entry: "budget-7", defaults: defaults))
        XCTAssertFalse(GuidePractice.isPractice(entry: "budget-8", defaults: defaults))
        XCTAssertFalse(GuidePractice.isPractice(entry: "", defaults: defaults))
        defaults.removePersistentDomain(forName: "GuideTests.practice")
        // Made from the sample, it isn't taken for one (it has its own bar, not the sample's).
        let budget = try NativeCore.engine("practiceBudget", params: ["month": .string(Dates.currentMonth), "today": .string(Dates.today), "currency": "EUR"])
        XCTAssertEqual(budget.text("currency"), "EUR")
        var marked = budget
        marked["practice"] = [:]
        XCTAssertTrue(StarterBudget.isSample(budget))
        XCTAssertFalse(StarterBudget.isSample(marked))
    }

    /// Learn for the iPhone (guide/content.rs): four tracks, a question on most lessons, tasks and
    /// tours; Bank texts is Android's alone.
    func testLearnIsReadFromTheEngine() throws {
        let learn = try XCTUnwrap(Guide.learn())
        XCTAssertEqual(learn.tracks.map(\.id), ["method", "cards", "money", "app"])
        XCTAssertEqual(learn.tracks.first?.lessons.first?.id, "minute")
        XCTAssertEqual(learn.lesson("minute")?.cards.map(\.id), ["have", "jobs", "bend", "ahead", "again"])
        XCTAssertNil(learn.lesson("texts"))
        let question = try XCTUnwrap(learn.lesson("overspend")?.question)
        XCTAssertEqual(question.answers.count, 3)
        XCTAssertTrue(question.answers.indices.contains(question.right))
        XCTAssertFalse(question.why.isEmpty)
        XCTAssertEqual(learn.lesson("overspend")?.task, "cover")
        XCTAssertEqual(learn.lesson("adding")?.tour, "transactions")
        XCTAssertEqual(learn.tasks.count, 10)
        XCTAssertEqual(learn.stops("transactions").map(\.stop.id), ["add", "search", "row"])
        XCTAssertEqual(learn.stops("budget").map(\.stop), GuideStop.budget)
        XCTAssertTrue(learn.stops("transactions").allSatisfy { !$0.text.isEmpty })
        // Every word and lesson a page's help lists is one Learn has.
        for page in ["budget", "transactions", "accounts", "reports"] {
            for id in Guide.pageLessons(page) { XCTAssertNotNil(learn.lesson(id), "\(page): \(id)") }
            for id in Guide.pageTerms(page) { XCTAssertNotNil(learn.term(id), "\(page): \(id)") }
        }
        XCTAssertTrue(learn.glossary.allSatisfy { $0.lesson.map { learn.lesson($0) != nil } ?? true })
        // The glossary's search: in the word or what it says.
        XCTAssertEqual(Guide.search(learn.glossary, "").count, learn.glossary.count)
        XCTAssertTrue(Guide.search(learn.glossary, "unASSIGNED").contains { $0.id == "unassigned" })
        XCTAssertTrue(Guide.search(learn.glossary, "zzzz").isEmpty)
    }

    /// The engine's explanations, first month and check-in, as the app reads them, on the practice
    /// budget: each sum adds up to the number it explains.
    func testExplanationsJourneyAndCheckinAreReadFromTheEngine() throws {
        let month = Dates.currentMonth
        let today = Dates.today
        let budget = try NativeCore.engine("practiceBudget", params: ["month": .string(month), "today": .string(today), "currency": "USD"])
        let unassigned = try XCTUnwrap(GuideExplanation(try NativeCore.engine("guideExplain", budget: budget,
                                                                              params: ["month": .string(month), "subject": ["kind": "unassigned"]])))
        XCTAssertEqual(unassigned.lines.reduce(0) { $0 + $1.amount }, unassigned.total.amount)
        XCTAssertEqual(unassigned.lesson, "unassigned")
        XCTAssertFalse(unassigned.says.isEmpty)
        for category in budget.rows("categories") {
            let id = category.text("id")
            let e = try XCTUnwrap(GuideExplanation(try NativeCore.engine("guideExplain", budget: budget,
                                                                         params: ["month": .string(month), "subject": ["kind": "category", "id": .string(id)]])))
            XCTAssertEqual(e.lines.reduce(0) { $0 + $1.amount }, e.total.amount, id)
            XCTAssertEqual(e.categoryId, id)
        }
        let journey = try XCTUnwrap(GuideJourney(try NativeCore.engine("guideJourney", budget: budget, params: ["today": .string(today), "ticks": []])))
        XCTAssertEqual(journey.milestones.map(\.id), ["accounts", "assigned", "spending", "bent", "second"])
        XCTAssertFalse(journey.milestones[0].done, "not until the person says every account is in")
        XCTAssertEqual(journey.milestones[0].other?.kind, "tick")
        let ticked = try XCTUnwrap(GuideJourney(try NativeCore.engine("guideJourney", budget: budget, params: ["today": .string(today), "ticks": ["accounts"]])))
        XCTAssertTrue(ticked.milestones[0].done)
        let checkin = try XCTUnwrap(GuideCheckin(try NativeCore.engine("guideCheckin", budget: budget, params: ["today": .string(today)])))
        XCTAssertEqual(checkin.steps.map(\.id), ["spending", "categorize", "reconcile", "cover", "assign"])
        XCTAssertFalse(checkin.steps[0].done)
        XCTAssertEqual(checkin.steps[0].other?.kind, "import")
        XCTAssertFalse(checkin.closing.text.isEmpty)
        XCTAssertNil(GuideJourney(.null))
        XCTAssertNil(GuideExplanation(.null))
    }

    func testTheReminderIsSundaysAtSixInTheEvening() {
        let trigger = GuideReminder.trigger()
        XCTAssertTrue(trigger.repeats)
        XCTAssertEqual(trigger.dateComponents.weekday, 1)
        XCTAssertEqual(trigger.dateComponents.hour, 18)
        XCTAssertEqual(trigger.dateComponents.minute, 0)
        XCTAssertNil(trigger.dateComponents.day)
    }

    /// Other pages' tours keep their stops in the engine's order, as Budget's do.
    func testAPagesTourKeepsItsStopsOnScreen() {
        let screen = CGRect(x: 0, y: 59, width: 402, height: 815)
        let add = GuideStop(page: "transactions", id: "add"), row = GuideStop(page: "transactions", id: "row")
        let search = GuideStop(page: "transactions", id: "search")
        let frames: [GuideStop: CGRect] = [row: CGRect(x: 0, y: 200, width: 402, height: 60), add: CGRect(x: 250, y: 740, width: 136, height: 48)]
        XCTAssertEqual(Guide.keptStops(frames, visible: screen, order: [add, search, row]), [add, row])
        // Budget's stops aren't another page's.
        XCTAssertEqual(Guide.keptStops(frames, visible: screen), [])
    }
}
