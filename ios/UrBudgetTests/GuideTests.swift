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
        {"id":"overspent","title":"Overspending happens","text":"Food is {amount} over.","action":{"kind":"cover","label":"Move money"},
         "amount":5000,"categoryId":"food"}
        """)
        let tip = try XCTUnwrap(Guide.tip(reply))
        XCTAssertEqual(tip.id, "overspent")
        XCTAssertEqual(tip.action, GuideTip.Action(kind: "cover", label: "Move money"))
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
        XCTAssertTrue(cards.allSatisfy { !$0.title.isEmpty && !$0.text.isEmpty && !$0.rows.isEmpty })
        XCTAssertEqual(cards[0].total?.amount, 100_000)
        XCTAssertEqual(cards[0].total?.tone, "positive")
        // A total is the sum of the rows above it; a card whose point isn't a sum has none.
        for card in cards {
            if let total = card.total { XCTAssertEqual(card.rows.reduce(0) { $0 + $1.amount }, total.amount, card.id) }
        }
        XCTAssertNil(cards[2].total)
        XCTAssertNil(cards[3].total)
        // Money moved from one category to cover another: drawn as before → after, and Unassigned
        // as it was.
        XCTAssertEqual(cards[2].rows.map(\.before), [-4_000, 15_000, nil])
        XCTAssertEqual(cards[2].rows.map(\.amount), [0, 11_000, 0])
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
        // How budgeting works finished on this device: the tour comes first, the method second.
        let seen = Guide.tipSeen([], lessons: ["minute"])
        XCTAssertEqual(seen, ["minuteDone"])
        XCTAssertEqual(Guide.tipSeen(["welcome"], lessons: ["ahead"]), ["welcome"])
        XCTAssertEqual(Guide.tipSeen(["minuteDone"], lessons: ["minute"]), ["minuteDone"])
        let after = try XCTUnwrap(Guide.tip(try NativeCore.engine("guideTip", budget: budget, params: Guide.tipParams(month: month, today: today, seen: seen))))
        XCTAssertEqual(after.id, "welcome")
        XCTAssertEqual(after.action.kind, "tour")
        XCTAssertEqual(after.other?.kind, "lesson")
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

    /// A tick made for a move that then wasn't saved is taken back, and only that tick.
    func testATickCanBeTakenBack() {
        let defaults = UserDefaults(suiteName: "GuideTests.unmark")!
        defaults.removePersistentDomain(forName: "GuideTests.unmark")
        let ticks = Guide.ticksKey("abc")
        // Nothing kept: nothing to take back, and nothing written.
        Guide.unmark("moved", in: ticks, defaults: defaults)
        XCTAssertNil(defaults.string(forKey: ticks))
        Guide.mark("accounts", in: ticks, defaults: defaults)
        Guide.mark("moved", in: ticks, defaults: defaults)
        Guide.unmark("moved", in: ticks, defaults: defaults)
        XCTAssertEqual(Guide.seen(defaults.string(forKey: ticks)), ["accounts"])
        // One that isn't there leaves the rest as they were.
        Guide.unmark("moved", in: ticks, defaults: defaults)
        XCTAssertEqual(defaults.string(forKey: ticks), "accounts")
        Guide.unmark("accounts", in: ticks, defaults: defaults)
        XCTAssertEqual(Guide.seen(defaults.string(forKey: ticks)), [])
        defaults.removePersistentDomain(forName: "GuideTests.unmark")
    }

    private func milestones(_ done: [Bool]) -> GuideJourney {
        let ids = ["accounts", "assigned", "spending", "bent", "second"]
        return GuideJourney(milestones: zip(ids, done).map { GuideMilestone(id: $0, title: $0, text: "", done: $1) })
    }

    /// A milestone done once stays done, even when the budget no longer shows it (money spent after
    /// Unassigned reached 0).
    /// The first month is asked for with the app's ticks and every milestone kept as done, each
    /// once, so the engine counts them done.
    func testTheFirstMonthIsAskedForWithTicksAndKeptMilestones() {
        let params = Guide.journeyParams(today: "2026-12-02", ticks: ["accounts", "moved"], kept: "accounts,assigned,spending")
        XCTAssertEqual(params.text("today"), "2026-12-02")
        XCTAssertEqual(params["ticks"].array.map(\.string), ["accounts", "moved", "assigned", "spending"])
        XCTAssertEqual(Guide.journeyParams(today: "2026-12-02", ticks: [], kept: nil)["ticks"].array.count, 0)
    }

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
        // Every page's help lists the engine's lessons and words, each one Learn has.
        XCTAssertEqual(Set(learn.pageHelp.keys), ["budget", "transactions", "accounts", "reports"])
        for (page, help) in learn.pageHelp {
            XCTAssertFalse(help.lessons.isEmpty, page)
            for id in help.lessons { XCTAssertNotNil(learn.lesson(id), "\(page): \(id)") }
            for id in help.terms { XCTAssertNotNil(learn.term(id), "\(page): \(id)") }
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
        XCTAssertEqual(checkin.steps[0].other?.kind, "import")
        // Add what you spent is done for a day after something is entered, and asks again
        // with nothing entered.
        var empty = budget
        empty["transactions"] = []
        let none = try XCTUnwrap(GuideCheckin(try NativeCore.engine("guideCheckin", budget: empty, params: ["today": .string(today)])))
        XCTAssertFalse(none.steps[0].done)
        var entered = empty
        var purchase = try XCTUnwrap(budget.rows("transactions").last { $0.long("amount") < 0 && $0["transferAccountId"].isNull })
        purchase["id"] = "guide-test-entry"
        purchase["date"] = .string(today)
        purchase.remove("createdAt")
        entered["transactions"] = [purchase]
        let fresh = try XCTUnwrap(GuideCheckin(try NativeCore.engine("guideCheckin", budget: entered, params: ["today": .string(today)])))
        XCTAssertTrue(fresh.steps[0].done)
        XCTAssertFalse(checkin.closing.text.isEmpty)
        XCTAssertNil(GuideJourney(.null))
        XCTAssertNil(GuideExplanation(.null))
    }

    /// One guide card at a time at the top of Budget: practice has its bar alone; otherwise what's
    /// left of setting up, then a tip that's due, then the first month, then the note to add an account.
    func testBudgetShowsOneGuideCardAtATime() {
        XCTAssertEqual(Guide.budgetCard(practice: true, setup: true, tip: true, firstMonth: true, noAccounts: false), .practice)
        XCTAssertEqual(Guide.budgetCard(practice: false, setup: true, tip: true, firstMonth: true, noAccounts: true), .setup)
        // Hidden or done: the tip that waited for it.
        XCTAssertEqual(Guide.budgetCard(practice: false, setup: false, tip: true, firstMonth: true, noAccounts: false), .tip)
        // The tip closed or acted on: the first month comes back.
        XCTAssertEqual(Guide.budgetCard(practice: false, setup: false, tip: false, firstMonth: true, noAccounts: true), .firstMonth)
        XCTAssertEqual(Guide.budgetCard(practice: false, setup: false, tip: false, firstMonth: false, noAccounts: true), .account)
        XCTAssertEqual(Guide.budgetCard(practice: false, setup: false, tip: false, firstMonth: false, noAccounts: false), .none)
    }

    /// Learn's tours: one per page that has one, in the tabs' order, each one the engine has stops for.
    func testLearnListsATourForEveryPageWithOne() throws {
        XCTAssertEqual(Guide.tourPages.map(\.page), ["budget", "transactions", "accounts", "reports"])
        let learn = try XCTUnwrap(Guide.learn())
        for page in Guide.tourPages.map(\.page) { XCTAssertFalse(learn.stops(page).isEmpty, page) }
    }

    /// A check-in step that has just become done (to go back to the check-in from where it was done).
    func testACheckinStepJustDoneIsKnown() throws {
        let step = { (done: Bool) -> JSON in
            ["steps": [["id": "categorize", "title": "Give everything a category", "detail": ["text": "x"], "done": .bool(done)]], "closing": ["text": "y"]]
        }
        let open = try XCTUnwrap(GuideCheckin(step(false)))
        let done = try XCTUnwrap(GuideCheckin(step(true)))
        XCTAssertTrue(Guide.stepDone("categorize", was: open, now: done))
        XCTAssertFalse(Guide.stepDone("categorize", was: done, now: done))
        XCTAssertFalse(Guide.stepDone("categorize", was: nil, now: done), "not as the check-in first opens")
        XCTAssertFalse(Guide.stepDone("reconcile", was: open, now: done))
    }

    func testTheReminderIsSundaysAtSixInTheEvening() {
        let trigger = GuideReminder.trigger()
        XCTAssertTrue(trigger.repeats)
        XCTAssertEqual(trigger.dateComponents.weekday, 1)
        XCTAssertEqual(trigger.dateComponents.hour, 18)
        XCTAssertEqual(trigger.dateComponents.minute, 0)
        XCTAssertNil(trigger.dateComponents.day)
    }

    /// F18: ISO weekdays (Monday 1 to Sunday 7) to Apple's (Sunday 1 to Saturday 7) and back.
    func testTheReminderDayMapsBetweenISOAndApple() {
        XCTAssertEqual((1...7).map(GuideReminder.Time.apple(iso:)), [2, 3, 4, 5, 6, 7, 1])
        XCTAssertEqual((1...7).map { GuideReminder.Time.iso(apple: GuideReminder.Time.apple(iso: $0)) }, Array(1...7))
        XCTAssertEqual((1...7).map(GuideReminder.Time.iso(apple:)), [7, 1, 2, 3, 4, 5, 6])
        // The default is Sunday at 18:00, which is the trigger it always had.
        XCTAssertEqual(GuideReminder.Time.standard.components, GuideReminder.trigger().dateComponents)
        // A day and time chosen: Friday at 07:30.
        let friday = GuideReminder.trigger(GuideReminder.Time(weekday: 5, hour: 7, minute: 30))
        XCTAssertTrue(friday.repeats)
        XCTAssertEqual([friday.dateComponents.weekday, friday.dateComponents.hour, friday.dateComponents.minute], [6, 7, 30])
        XCTAssertNil(friday.dateComponents.day)
        // The days in the order the region's week runs.
        XCTAssertEqual(GuideReminder.weekdays(firstWeekday: 1), [7, 1, 2, 3, 4, 5, 6])
        XCTAssertEqual(GuideReminder.weekdays(firstWeekday: 2), [1, 2, 3, 4, 5, 6, 7])
        XCTAssertEqual(GuideReminder.weekdays(firstWeekday: 7), [6, 7, 1, 2, 3, 4, 5])
    }

    /// The day and time are kept on this phone; anything missing or out of range is Sunday at 18:00.
    func testTheReminderTimeIsKeptOnThePhone() {
        let defaults = UserDefaults(suiteName: "GuideTests.reminderTime")!
        defaults.removePersistentDomain(forName: "GuideTests.reminderTime")
        XCTAssertEqual(GuideReminder.Time.load(defaults), .standard)
        let chosen = GuideReminder.Time(weekday: 5, hour: 7, minute: 30)
        chosen.save(defaults)
        XCTAssertEqual(GuideReminder.Time.load(defaults), chosen)
        // Switched off and on again, the choice is still there: turning it off touches only the request.
        defaults.set("off", forKey: Guide.reminderKey)
        XCTAssertEqual(GuideReminder.Time.load(defaults), chosen)
        defaults.set(9, forKey: GuideReminder.Time.weekdayKey)
        defaults.set(24, forKey: GuideReminder.Time.hourKey)
        XCTAssertEqual(GuideReminder.Time.load(defaults), GuideReminder.Time(weekday: 7, hour: 18, minute: 30))
        XCTAssertEqual([GuideReminder.Time.weekdayKey, GuideReminder.Time.hourKey, GuideReminder.Time.minuteKey],
                       ["guide.reminder.weekday", "guide.reminder.hour", "guide.reminder.minute"])
        defaults.removePersistentDomain(forName: "GuideTests.reminderTime")
    }

    /// The next time it's planned for, on the phone's clock, through a change of day, both clock
    /// changes and a move to another time zone.
    func testTheReminderNextTimeFollowsThePhonesClock() throws {
        func calendar(_ zone: String) -> Calendar {
            var calendar = Calendar(identifier: .gregorian)
            calendar.timeZone = TimeZone(identifier: zone)!
            return calendar
        }
        func at(_ text: String) -> Date { ISO8601DateFormatter().date(from: text)! }
        let riyadh = calendar("Asia/Riyadh")
        // Sunday at 18:00, then changed to Friday at 07:30 that Sunday evening: next is that Friday.
        let sunday = at("2026-12-20T16:00:00Z") // 19:00 in Riyadh, after this Sunday's
        XCTAssertEqual(GuideReminder.next(after: sunday, .standard, calendar: riyadh), at("2026-12-27T15:00:00Z"))
        let friday = GuideReminder.Time(weekday: 5, hour: 7, minute: 30)
        XCTAssertEqual(GuideReminder.next(after: sunday, friday, calendar: riyadh), at("2026-12-25T04:30:00Z"))
        // Just before it, it's that same day; at it, the next week's.
        XCTAssertEqual(GuideReminder.next(after: at("2026-12-25T04:29:00Z"), friday, calendar: riyadh), at("2026-12-25T04:30:00Z"))
        XCTAssertEqual(GuideReminder.next(after: at("2026-12-25T04:30:00Z"), friday, calendar: riyadh), at("2027-01-01T04:30:00Z"))
        // Clocks forward (New York, 14 March 2027, 02:00 to 03:00): 02:30 that Sunday doesn't
        // exist, so it's the first time after the gap.
        let newYork = calendar("America/New_York")
        let skipped = GuideReminder.Time(weekday: 7, hour: 2, minute: 30)
        let forward = try XCTUnwrap(GuideReminder.next(after: at("2027-03-13T12:00:00Z"), skipped, calendar: newYork))
        XCTAssertEqual(newYork.dateComponents([.day, .hour], from: forward), DateComponents(day: 14, hour: 3))
        XCTAssertEqual(forward, at("2027-03-14T07:00:00Z"))
        // Clocks back (7 November 2027, 02:00 to 01:00): 01:30 comes twice, and it's the first.
        let repeated = GuideReminder.Time(weekday: 7, hour: 1, minute: 30)
        let back = try XCTUnwrap(GuideReminder.next(after: at("2027-11-06T12:00:00Z"), repeated, calendar: newYork))
        XCTAssertEqual(back, at("2027-11-07T05:30:00Z"))
        // Once, not twice: from the first, the next is a week on.
        XCTAssertEqual(GuideReminder.next(after: back, repeated, calendar: newYork), at("2027-11-14T06:30:00Z"))
        // Moved to another time zone: 18:00 on that zone's clock, which in London is still to come that Sunday.
        let london = calendar("Europe/London")
        XCTAssertEqual(GuideReminder.next(after: sunday, .standard, calendar: london), at("2026-12-20T18:00:00Z"))
    }

    /// Exactly one request waits, for the time chosen: none, two, another time or a one-off isn't it.
    func testOnlyOneReminderRequestWaits() {
        let time = GuideReminder.Time(weekday: 5, hour: 7, minute: 30)
        let content = UNMutableNotificationContent()
        func request(_ trigger: UNNotificationTrigger, id: String = GuideReminder.id) -> UNNotificationRequest {
            UNNotificationRequest(identifier: id, content: content, trigger: trigger)
        }
        let ours = request(GuideReminder.trigger(time))
        XCTAssertTrue(GuideReminder.matches([ours], time))
        XCTAssertTrue(GuideReminder.matches([ours, request(GuideReminder.trigger(.standard), id: "other")], time))
        XCTAssertFalse(GuideReminder.matches([], time))
        XCTAssertFalse(GuideReminder.matches([ours, ours], time))
        XCTAssertFalse(GuideReminder.matches([request(GuideReminder.trigger(.standard))], time))
        XCTAssertFalse(GuideReminder.matches([request(UNCalendarNotificationTrigger(dateMatching: time.components, repeats: false))], time))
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

    // MARK: The forms' tours

    /// Each form's stops in the order its fields are laid out on the iPhone, leaving out the ones
    /// the form doesn't show as it stands.
    func testAFormsTourFollowsItsFieldsAndSkipsWhatIsntThere() {
        // A new transaction: a transfer is an account picked in the payee list, so its stop is the
        // payee's row; Split's button is under Cleared.
        XCTAssertEqual(Guide.transactionStops(splitting: false, needsCategory: true, clearable: true),
                       ["amount", "payee", "transfer", "category", "cleared", "split"])
        // A transfer between two budget accounts has no category, and nothing to split.
        XCTAssertEqual(Guide.transactionStops(splitting: false, needsCategory: false, clearable: true),
                       ["amount", "payee", "transfer", "cleared"])
        // A split's lines take the category's place, above Cleared.
        XCTAssertEqual(Guide.transactionStops(splitting: true, needsCategory: true, clearable: true),
                       ["amount", "payee", "transfer", "split", "cleared"])
        // A reconciled transaction's Cleared is a lock, not a switch.
        XCTAssertEqual(Guide.transactionStops(splitting: false, needsCategory: true, clearable: false),
                       ["amount", "payee", "transfer", "category", "split"])
        XCTAssertEqual(Guide.formField("transaction", "transfer"), "payee")
        XCTAssertEqual(Guide.formField("transaction", "category"), "category")
        XCTAssertEqual(Guide.formField("target", "amount"), "amount")

        // Count in net worth is a tracking account's alone.
        XCTAssertEqual(Guide.accountStops(tracking: false), ["type", "balance"])
        XCTAssertEqual(Guide.accountStops(tracking: true), ["type", "balance", "netWorth"])

        // A new target (set aside each month) has no due date; the amount is at the form's top.
        XCTAssertEqual(Guide.targetStops(behaviour: "set", cadence: 1, interval: 1), ["amount", "behavior", "repeat", "due"])
        // Yearly, every few months, weekly (its day) and once by a date each ask when.
        XCTAssertEqual(Guide.targetStops(behaviour: "refill", cadence: 13, interval: 1), ["amount", "behavior", "repeat", "due"])
        XCTAssertEqual(Guide.targetStops(behaviour: "set", cadence: 1, interval: 3), ["amount", "behavior", "repeat", "due"])
        XCTAssertEqual(Guide.targetStops(behaviour: "set", cadence: 2, interval: 1), ["amount", "behavior", "repeat", "due"])
        XCTAssertEqual(Guide.targetStops(behaviour: "set", cadence: 0, interval: 1), ["amount", "behavior", "repeat", "due"])
        // A balance to keep doesn't repeat or fall due; one to reach by a date has its date.
        XCTAssertEqual(Guide.targetStops(behaviour: "TB", cadence: 1, interval: 1), ["amount", "behavior"])
        XCTAssertEqual(Guide.targetStops(behaviour: "TBD", cadence: 1, interval: 1), ["amount", "behavior", "due"])
        XCTAssertEqual(Guide.targetStops(behaviour: "MF", cadence: 1, interval: 1), ["amount", "behavior"])
        // A target that can change from a later month ends at "Change from a later month…" (Request 59).
        XCTAssertEqual(Guide.targetStops(behaviour: "set", cadence: 1, interval: 1, changes: true), ["amount", "behavior", "repeat", "due", "changes"])
        XCTAssertEqual(Guide.targetStops(behaviour: "TB", cadence: 1, interval: 1, changes: true), ["amount", "behavior", "changes"])
    }

    /// A field of several rows (the direction and the amount, a picker's first and last choice) is
    /// where its parts are together; one not laid out has no frame.
    func testAFieldOfSeveralRowsIsItsPartsTogether() {
        let frames: [String: CGRect] = [
            "amount#0": CGRect(x: 16, y: 100, width: 370, height: 32),
            "amount#1": CGRect(x: 16, y: 140, width: 370, height: 90),
            "amountless": CGRect(x: 0, y: 0, width: 10, height: 10),
            "payee": CGRect(x: 16, y: 260, width: 370, height: 44),
            "cleared": .zero,
        ]
        XCTAssertEqual(Guide.fieldFrame(frames, "amount"), CGRect(x: 16, y: 100, width: 370, height: 130))
        XCTAssertEqual(Guide.fieldFrame(frames, "payee"), frames["payee"])
        XCTAssertNil(Guide.fieldFrame(frames, "cleared"))
        XCTAssertNil(Guide.fieldFrame(frames, "split"))
        // A choice's label, short of its tick, has the form's whole row; nothing laid out leaves it be.
        let choice = CGRect(x: 36, y: 400, width: 280, height: 60)
        XCTAssertEqual(Guide.acrossRows(choice, frames), CGRect(x: 0, y: 400, width: 386, height: 60))
        XCTAssertEqual(Guide.acrossRows(choice, ["payee": frames["payee"]!]), CGRect(x: 16, y: 400, width: 370, height: 60))
        XCTAssertEqual(Guide.acrossRows(choice, [:]), choice)
    }

    /// A form's tour starts by itself only when the guide opened the form or in practice, with
    /// tips on, and only the once on this device.
    func testAFormsTourStartsByItselfOnceFromTheGuideOrInPractice() throws {
        XCTAssertTrue(Guide.formTourStartsItself("transaction", guided: true, practice: false, tipsOn: true, seen: []))
        XCTAssertTrue(Guide.formTourStartsItself("target", guided: false, practice: true, tipsOn: true, seen: ["transaction"]))
        // An ordinary open: someone who has used the app for years sees nothing new unasked.
        XCTAssertFalse(Guide.formTourStartsItself("transaction", guided: false, practice: false, tipsOn: true, seen: []))
        // Tips switched off in Settings.
        XCTAssertFalse(Guide.formTourStartsItself("transaction", guided: true, practice: true, tipsOn: false, seen: []))
        // Started once already on this device; another form's doesn't count.
        XCTAssertFalse(Guide.formTourStartsItself("account", guided: true, practice: true, tipsOn: true, seen: ["transaction", "account"]))
        XCTAssertTrue(Guide.formTourStartsItself("account", guided: true, practice: false, tipsOn: true, seen: ["transaction", "target"]))

        // As the device keeps the switch and the tours started.
        let suite = "GuideTests.forms"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defaults.removePersistentDomain(forName: suite)
        XCTAssertEqual(Guide.formsKey, "guide.forms")
        XCTAssertTrue(Guide.formTourStartsItself("account", guided: true, practice: false, defaults: defaults))
        XCTAssertFalse(Guide.formTourStartsItself("account", guided: false, practice: false, defaults: defaults))
        defaults.set("off", forKey: Guide.tipsKey)
        XCTAssertFalse(Guide.formTourStartsItself("account", guided: true, practice: true, defaults: defaults))
        defaults.set("on", forKey: Guide.tipsKey)
        Guide.mark("account", in: Guide.formsKey, defaults: defaults)
        XCTAssertFalse(Guide.formTourStartsItself("account", guided: true, practice: true, defaults: defaults))
        XCTAssertTrue(Guide.formTourStartsItself("transaction", guided: false, practice: true, defaults: defaults))
        defaults.removePersistentDomain(forName: suite)
    }

    /// The tour runs the stops it's given, is marked seen as it starts, points the transfer at the
    /// payee's row, and keeps the gap where it was while the next field comes into view.
    @MainActor func testAFormsTourStepsThroughItsFields() throws {
        let suite = "GuideTests.formTour"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defaults.removePersistentDomain(forName: suite)
        let tour = GuideFormTour("transaction", defaults: defaults)
        XCTAssertFalse(tour.active)
        // Nothing to show is no tour, and nothing seen.
        tour.begin([])
        XCTAssertFalse(tour.running)
        XCTAssertNil(defaults.string(forKey: Guide.formsKey))

        let owner = UUID()
        let payee = CGRect(x: 16, y: 260, width: 370, height: 44)
        tour.place("amount#0", CGRect(x: 16, y: 100, width: 370, height: 32), owner: owner)
        tour.place("amount#1", CGRect(x: 16, y: 140, width: 370, height: 90), owner: owner)
        tour.place("payee", payee, owner: owner)
        tour.begin([("amount", "How much"), ("payee", "Who"), ("transfer", "Between your accounts"), ("cleared", "Once your bank shows it")])
        XCTAssertEqual(Guide.seen(defaults.string(forKey: Guide.formsKey)), ["transaction"])
        XCTAssertTrue(tour.active)
        XCTAssertEqual(tour.current, "amount")
        XCTAssertEqual(tour.text, "How much")
        XCTAssertEqual(tour.target, CGRect(x: 16, y: 100, width: 370, height: 130))
        tour.next()
        XCTAssertEqual(tour.field, "payee")
        XCTAssertEqual(tour.target, payee)
        tour.next()
        XCTAssertEqual(tour.current, "transfer")
        XCTAssertEqual(tour.field, "payee")
        XCTAssertEqual(tour.text, "Between your accounts")
        XCTAssertEqual(tour.target, payee)
        // Cleared isn't laid out yet (below the fold): the gap stays put until it is.
        tour.next()
        XCTAssertEqual(tour.current, "cleared")
        XCTAssertEqual(tour.target, payee)
        let cleared = CGRect(x: 16, y: 700, width: 370, height: 44)
        tour.place("cleared", cleared, owner: owner)
        XCTAssertEqual(tour.target, cleared)
        // Another view's leaving doesn't take this one's frame away.
        tour.remove("cleared", owner: UUID())
        XCTAssertEqual(tour.target, cleared)
        tour.next()
        XCTAssertFalse(tour.active)
        XCTAssertNil(tour.current)
        XCTAssertNil(tour.target)
        defaults.removePersistentDomain(forName: suite)
    }

    /// Every lesson reads whole: each card has its words, a total under the rule is the sum of the
    /// rows above it, and a question has its answers and its why.
    /// Every term that names a lesson names one Learn has.
    func testEveryLessonAddsUpAndAnswersItsQuestion() throws {
        let learn = try XCTUnwrap(Guide.learn())
        let lessons = learn.tracks.flatMap(\.lessons)
        XCTAssertFalse(lessons.isEmpty)
        for lesson in lessons {
            XCTAssertFalse(lesson.title.isEmpty, lesson.id)
            XCTAssertFalse(lesson.cards.isEmpty, lesson.id)
            for card in lesson.cards {
                XCTAssertFalse(card.title.isEmpty, "\(lesson.id)/\(card.id)")
                XCTAssertFalse(card.text.isEmpty, "\(lesson.id)/\(card.id)")
                XCTAssertTrue(card.rows.allSatisfy { !$0.label.isEmpty }, "\(lesson.id)/\(card.id)")
                if let total = card.total {
                    XCTAssertEqual(card.rows.reduce(0) { $0 + $1.amount }, total.amount, "\(lesson.id)/\(card.id) doesn't add up")
                }
            }
            if let question = lesson.question {
                XCTAssertFalse(question.text.isEmpty, lesson.id)
                XCTAssertTrue(question.answers.allSatisfy { !$0.isEmpty }, lesson.id)
                XCTAssertFalse(question.why.isEmpty, lesson.id)
            }
            if let task = lesson.task { XCTAssertTrue(learn.tasks.contains { $0.id == task }, "\(lesson.id): \(task)") }
        }
        XCTAssertEqual(Set(lessons.map(\.id)).count, lessons.count, "a lesson id twice")
    }

    /// The forms' tours are the engine's, in the iPhone form's order: every stop the engine has is
    /// a field here, and a stop it has no words for is left out.
    func testTheFormsToursAreTheEngines() throws {
        let learn = try XCTUnwrap(Guide.learn())
        XCTAssertEqual(Set(learn.forms.keys), ["transaction", "account", "target"])
        let fullest = ["transaction": Guide.transactionStops(splitting: false, needsCategory: true, clearable: true),
                       "account": Guide.accountStops(tracking: true),
                       "target": Guide.targetStops(behaviour: "set", cadence: 13, interval: 1, changes: true)]
        for (form, order) in fullest {
            let stops = learn.formStops(form, order: order)
            XCTAssertEqual(stops.map(\.id), order, form)
            XCTAssertTrue(stops.allSatisfy { !$0.text.isEmpty }, form)
            XCTAssertEqual(Set(learn.forms[form]?.stops.map(\.id) ?? []), Set(order), form)
            XCTAssertFalse(learn.forms[form]?.title.isEmpty ?? true, form)
        }
        // The form's order, not the engine's: the target's amount is at the top of its form.
        XCTAssertEqual(learn.forms["target"]?.stops.first?.id, "behavior")
        XCTAssertEqual(learn.formStops("target", order: Guide.targetStops(behaviour: "set", cadence: 1, interval: 1)).map(\.id),
                       ["amount", "behavior", "repeat", "due"])
        XCTAssertEqual(learn.formStops("account", order: ["type", "colour", "balance"]).map(\.id), ["type", "balance"])
        XCTAssertTrue(learn.formStops("loan", order: ["amount"]).isEmpty)
        // The Transactions page's help has payee and memo among its words.
        XCTAssertTrue(learn.pageHelp["transactions"]?.terms.contains("payee") == true)
        XCTAssertTrue(learn.pageHelp["transactions"]?.terms.contains("memo") == true)
        XCTAssertNotNil(learn.term("payee"))
        XCTAssertNotNil(learn.term("memo"))
    }
}
