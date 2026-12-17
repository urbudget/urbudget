package app.urbudget.nativeapp

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.DayOfWeek
import java.time.ZoneId
import java.time.ZonedDateTime

/** The guide's logic outside its drawing (Guide.kt): what's kept, the engine's replies, the markers, and the tour's stops. */
class GuideTest {
    @Test fun seenTipsAreKeptAsCommaSeparatedIds() {
        assertEquals(emptySet<String>(), GuideMemory.parseSeen(null))
        assertEquals(emptySet<String>(), GuideMemory.parseSeen(""))
        assertEquals(listOf("welcome", "overspent"), GuideMemory.parseSeen("welcome, overspent,,welcome ").toList())
        assertEquals("welcome,overspent", GuideMemory.formatSeen(linkedSetOf("welcome", "overspent")))
        // Read back as written, whatever order or spacing it was given in.
        val seen = linkedSetOf("welcome", "newMonth", "allAssigned")
        assertEquals(seen, GuideMemory.parseSeen(GuideMemory.formatSeen(seen)))
        // An id can't break the list apart.
        assertEquals("welcome", GuideMemory.formatSeen(linkedSetOf("welcome", "a,b", " ")))
    }

    @Test fun tipsAreOnUnlessTurnedOff() {
        assertTrue(GuideMemory.tipsOn(null))
        assertTrue(GuideMemory.tipsOn("on"))
        assertTrue(GuideMemory.tipsOn(""))
        assertFalse(GuideMemory.tipsOn("off"))
        assertFalse(GuideMemory.tipsOn(GuideMemory.tipsValue(false)))
        assertTrue(GuideMemory.tipsOn(GuideMemory.tipsValue(true)))
    }

    @Test fun tipsShowOnlyInTodaysMonthWithTheSwitchOn() {
        assertTrue(tipsShown("2026-12", "2026-12", on = true))
        assertFalse(tipsShown("2026-11", "2026-12", on = true))
        assertFalse(tipsShown("2027-01", "2026-12", on = true))
        assertFalse(tipsShown("2026-12", "2026-12", on = false))
    }

    @Test fun markersAreFilledWithTheAppsOwnFormats() {
        assertEquals("Groceries is 40.00 SAR over. Move money.", fillTip("Groceries is {amount} over. Move money.", "40.00 SAR", null))
        assertEquals("It's December. Now give this month's money its jobs.", fillTip("It's {month}. Now give this month's money its jobs.", null, "December"))
        assertEquals("ديسمبر و 5.00", fillTip("{month} و {amount}", "5.00", "ديسمبر"))
        assertEquals("Nothing to fill.", fillTip("Nothing to fill.", "1.00", "May"))
        // Nothing to fill it with: the marker stays rather than a blank.
        assertEquals("{amount} is waiting.", fillTip("{amount} is waiting.", null, "May"))
    }

    @Test fun theEnginesTipIsReadWithItsWaysOn() {
        val welcome = parseTip(JSONObject("""{"id":"welcome","title":"New to envelope budgeting?","text":"Learn the method.",
            "action":{"kind":"lesson","label":"How it works"},"other":{"kind":"tour","label":"Show me around"}}"""))!!
        assertEquals("welcome", welcome.id)
        assertEquals(TipAction("lesson", "How it works"), welcome.action)
        assertEquals(TipAction("tour", "Show me around"), welcome.other)
        assertNull(welcome.amount)
        val over = parseTip(JSONObject("""{"id":"overspent","title":"Overspending happens","text":"Food is {amount} over.",
            "action":{"kind":"cover","label":"Move money"},"amount":5000,"categoryId":"food"}"""))!!
        assertEquals(5000L, over.amount)
        assertEquals("food", over.categoryId)
        assertNull(over.other)
        val card = parseTip(JSONObject("""{"id":"card","title":"Paying by card","text":"…","action":{"kind":"guide","label":"How cards work"},"path":"/guides/credit-cards/"}"""))!!
        assertEquals("/guides/credit-cards/", card.path)
        // No tip: the engine's null, as a query wraps it.
        assertNull(parseTip(JSONObject("""{"items":null}""")))
        assertNull(parseTip(null))
        assertNull(parseTip(JSONObject("""{"id":"welcome"}""")))
    }

    @Test fun theLessonIsReadCardByCard() {
        val cards = parseLesson(JSONObject("""{"cards":[
            {"id":"have","title":"Budget the money you have","text":"Start…","rows":[{"label":"Checking","amount":80000},{"label":"Savings","amount":20000}],
             "total":{"label":"You have","amount":100000,"tone":"positive"}},
            {"id":"bend","title":"Spend","text":"…","rows":[{"label":"Groceries","amount":0,"before":-4000,"tone":"positive"},{"label":"Fun","amount":11000,"before":15000}]},
            {"id":"again","title":"Again","text":"…","rows":[]}]}"""))
        assertEquals(listOf("have", "bend", "again"), cards.map { it.id })
        assertEquals(LessonRow("You have", 100_000, null, "positive"), cards[0].total)
        assertEquals(LessonRow("Groceries", 0, -4_000, "positive"), cards[1].rows[0])
        assertEquals(LessonRow("Fun", 11_000, 15_000, null), cards[1].rows[1])
        assertNull(cards[1].total)
        assertTrue(cards[2].rows.isEmpty())
        assertTrue(parseLesson(null).isEmpty())
        assertTrue(parseLesson(JSONObject("{}")).isEmpty())
    }

    private val window = Area(0f, 0f, 1080f, 2400f)
    /** The list's room: under a bar 250px tall, above the dock's 500px. */
    private val list = Area(0f, 250f, 1080f, 1900f)
    private fun row(id: String, top: Float) = mapOf(
        TourStops.assigned(id) to Area(600f, top, 800f, top + 100f),
        TourStops.available(id) to Area(820f, top, 1040f, top + 100f))
    private val page = mapOf(
        TourStops.UNASSIGNED to Area(40f, 300f, 1040f, 480f),
        TourStops.ADD to Area(700f, 1950f, 1040f, 2080f),
        TourStops.MONTH to Area(380f, 100f, 700f, 200f))

    @Test fun everyStopOnScreenIsKeptInOrder() {
        val stops = tourStops(page + row("rent", 700f) + row("food", 820f), listOf("rent", "food"), list, window)
        assertEquals(listOf("unassigned", "assigned", "available", "add", "month"), stops.map { it.name })
        assertEquals(listOf("unassigned", "assigned:rent", "available:rent", "add", "month"), stops.map { it.target })
    }

    @Test fun aCategoryUnderTheBarGivesWayToTheFirstWhollyInView() {
        val stops = tourStops(page + row("rent", 200f) + row("food", 820f), listOf("rent", "food"), list, window)
        assertEquals("assigned:food", stops.first { it.name == "assigned" }.target)
        // In the page's order, not the order the targets were found in.
        val ordered = tourStops(page + row("food", 820f) + row("rent", 700f), listOf("rent", "food"), list, window)
        assertEquals("available:rent", ordered.first { it.name == "available" }.target)
    }

    @Test fun stopsWithoutTheirTargetAreLeftOut() {
        // No categories yet, and no account to add a transaction to.
        val stops = tourStops(page - TourStops.ADD, emptyList(), list, window)
        assertEquals(listOf("unassigned", "month"), stops.map { it.name })
        // A category below the dock isn't on screen.
        assertEquals(listOf("unassigned", "add", "month"), tourStops(page + row("rent", 1850f), listOf("rent"), list, window).map { it.name })
        // Without the list's place nothing in it counts.
        assertEquals(listOf("add", "month"), tourStops(page + row("rent", 700f), listOf("rent"), null, window).map { it.name })
    }

    @Test fun nothingInTheListCountsBehindTheAddButton() {
        // The list's room runs to 1900px, but the add button floats over it from 1800px.
        val raised = page + (TourStops.ADD to Area(700f, 1800f, 1040f, 1930f))
        val stops = tourStops(raised + row("rent", 1750f), listOf("rent"), list, window)
        assertEquals(listOf("unassigned", "add", "month"), stops.map { it.name })
    }

    @Test fun anAddButtonBesideTheListHidesNoneOfIt() {
        // Unfolded, "+" heads the rail at the window's start, level with the top of the budget's list.
        val wide = Area(0f, 0f, 2076f, 2152f)
        val list = Area(260f, 250f, 2000f, 2152f)
        val targets = mapOf(TourStops.UNASSIGNED to Area(300f, 700f, 1950f, 820f), TourStops.ADD to Area(40f, 640f, 200f, 800f),
            TourStops.MONTH to Area(1100f, 100f, 1500f, 200f)) +
            mapOf(TourStops.assigned("rent") to Area(1500f, 1100f, 1700f, 1200f), TourStops.available("rent") to Area(1750f, 1100f, 1950f, 1200f))
        assertEquals(listOf("unassigned", "assigned", "available", "add", "month"), tourStops(targets, listOf("rent"), list, wide).map { it.name })
        // Floating over the list's foot, it still hides what's behind it.
        val floating = targets + (TourStops.ADD to Area(1700f, 1050f, 1990f, 1180f))
        assertEquals(listOf("unassigned", "add", "month"), tourStops(floating, listOf("rent"), list, wide).map { it.name })
    }

    @Test fun theBubbleGoesUnderItsTargetWhenItFits() {
        val place = placeBubble(Area(40f, 300f, 1040f, 480f), 900f, 400f, window, margin = 40f, gap = 30f)
        assertTrue(place.below)
        assertEquals(510f, place.y)
        assertEquals(90f, place.x) // Centred under it.
    }

    @Test fun theBubbleGoesOverATargetNearTheFoot() {
        val place = placeBubble(Area(700f, 1950f, 1040f, 2080f), 900f, 400f, window, margin = 40f, gap = 30f)
        assertFalse(place.below)
        assertEquals(1950f - 30f - 400f, place.y)
        // Kept inside the window's end rather than centred on the button.
        assertEquals(1080f - 40f - 900f, place.x)
    }

    @Test fun aBubbleWithoutRoomEitherSideStaysOnScreen() {
        val tall = Area(0f, 0f, 1080f, 1000f)
        val place = placeBubble(Area(100f, 400f, 300f, 600f), 600f, 700f, tall, margin = 20f, gap = 20f)
        assertTrue(place.y >= 20f && place.y + 700f <= 980f)
        assertEquals(20f, place.x)
    }

    // Part two (docs/plans/learn-the-method-2.md).

    @Test fun everyListIsKeptAsCommaSeparatedIdsAndTheRemindersAreChosen() {
        assertEquals(listOf("minute", "numbers"), GuideMemory.parseIds("minute,numbers,minute").toList())
        assertEquals("accounts,moved", GuideMemory.formatIds(linkedSetOf("accounts", "moved")))
        // Off unless turned on: the weekly reminder and the first month's hiding.
        assertFalse(GuideMemory.chosen(null))
        assertFalse(GuideMemory.chosen("off"))
        assertTrue(GuideMemory.chosen(GuideMemory.tipsValue(true)))
    }

    @Test fun theFirstMonthIsKeptPerBudget() {
        // The library keeps each budget in a folder named for its id: the same budget, the same key; another, its own.
        val home = "/data/user/0/app.urbudget/files/native/v2/budgets/b18ed35fd3a03a132ff0cec9e/budget.sqlite3"
        assertEquals("b18ed35fd3a03a132ff0cec9e", GuideMemory.budgetKey(home))
        assertEquals("guide.milestones.b18ed35fd3a03a132ff0cec9e", GuideMemory.forBudget(GuideMemory.MILESTONES, GuideMemory.budgetKey(home)))
        assertTrue(GuideMemory.budgetKey("/x/budgets/a/budget.sqlite3") != GuideMemory.budgetKey("/x/budgets/b/budget.sqlite3"))
        // A database named for itself is known by its name; nothing can break the key apart; a key even with no identity.
        assertEquals("3f2a-9c", GuideMemory.budgetKey("/x/library/3f2a-9c.sqlite"))
        assertEquals("ab", GuideMemory.budgetKey("/x/budgets/a,b/budget.sqlite3"))
        assertEquals("budget", GuideMemory.budgetKey(null))
    }

    @Test fun aSentencesAmountsComeApartToBeDrawnBold() {
        val parts = fillPhrase("{amount} is set aside for Visa, which is owed {amount2}. The other {amount3} isn't covered yet.", listOf("364.20", "1,564.20", "1,200.00"), emptyList())
        assertEquals(listOf("364.20", "1,564.20", "1,200.00"), parts.filter { it.amount }.map { it.text })
        assertEquals("364.20 is set aside for Visa, which is owed 1,564.20. The other 1,200.00 isn't covered yet.", parts.joinToString("") { it.text })
        // {amount} isn't taken for the start of {amount2}, and months are plain words.
        val months = fillPhrase("In {month} you planned {amount} and carried {amount3} into {month2}.", listOf("2,400.00", "1,870.40", "529.60"), listOf("October", "November"))
        assertEquals("In October you planned 2,400.00 and carried 529.60 into November.", months.joinToString("") { it.text })
        assertEquals(listOf("2,400.00", "529.60"), months.filter { it.amount }.map { it.text })
        // Nothing to fill a marker with: it stays, joined to the words around it.
        val short = fillPhrase("{amount} of {amount2}", listOf("5.00"), emptyList())
        assertEquals(listOf(PhrasePart("5.00", true), PhrasePart(" of {amount2}", false)), short)
        assertEquals(listOf(PhrasePart("No markers.", false)), fillPhrase("No markers.", listOf("1.00"), listOf("May")))
    }

    @Test fun aQuirkTipsAmountsMonthsAndWayOnAreRead() {
        val tip = parseTip(JSONObject("""{"id":"billSoon","title":"A bill on the way","text":"{amount} {amount2} {amount3}","action":{"kind":"fund","label":"Assign"},
            "amount":150000,"amounts":[150000,90000,60000],"months":[],"categoryId":"rent","lesson":"future"}"""))!!
        assertEquals(listOf(150_000L, 90_000L, 60_000L), tip.amounts)
        assertEquals(150_000L, tip.amount)
        assertEquals("future", tip.lesson)
        val reconcile = parseTip(JSONObject("""{"id":"reconcile","title":"…","text":"…","action":{"kind":"reconcile","label":"Reconcile"},"amounts":[],"months":["2026-11"],"accountId":"cash"}"""))!!
        assertEquals("cash", reconcile.accountId)
        assertEquals(listOf("2026-11"), reconcile.months)
        assertNull(reconcile.amount)
    }

    private val learnJson = JSONObject("""{"tracks":[{"id":"method","title":"The method","lessons":[
        {"id":"minute","title":"The method in a minute","summary":"Five ideas.","cards":[{"id":"have","title":"Have","text":"…","rows":[]}],
         "question":{"text":"Where does pay go?","answers":["Savings","Unassigned","Groceries"],"right":1,"why":"It waits for jobs."}},
        {"id":"unassigned","title":"Unassigned","summary":"…","cards":[{"id":"rest","title":"…","text":"…","rows":[]}],"task":"assignAll"}]},
        {"id":"app","title":"Using UrBudget","lessons":[{"id":"adding","title":"Adding a purchase","summary":"…","cards":[],"tour":"transactions"}]}],
        "glossary":[{"id":"unassigned","term":"Unassigned","text":"Money no category holds.","lesson":"unassigned"},{"id":"hidden","term":"Hidden category","text":"Out of sight."},
          {"id":"split","term":"Split","text":"One transaction, several categories.","lesson":"adding"}],
        "tours":[{"page":"transactions","title":"Tour of Transactions","stops":[{"id":"add","text":"Add here."},{"id":"search","text":"Find."},{"id":"row","text":"Tap one."}]}],
        "tasks":[{"id":"assignAll","title":"Assign all your money","hint":"Assign.","done":"All of it is assigned."}]}""")

    @Test fun learnIsReadWithItsQuestionsToursAndTasks() {
        val learn = parseLearn(learnJson)!!
        assertEquals(listOf("minute", "unassigned", "adding"), learn.lessons.map { it.id })
        val minute = learn.lesson("minute")!!
        assertEquals(2, minute.steps) // A card, then the question.
        assertEquals(1, minute.question!!.right)
        assertEquals("assignAll", learn.lesson("unassigned")!!.task)
        assertEquals(1, learn.lesson("unassigned")!!.steps)
        assertNull(learn.lesson("nope"))
        assertNull(learn.glossary.first { it.id == "hidden" }.lesson)
        // Adding a transaction is the one add button; the other stops are the page's own.
        assertEquals(listOf("add", "transactions:search", "transactions:row"), learn.tour("transactions")!!.stops.map { it.target })
        assertEquals("Find.", learn.tour("transactions")!!.stops[1].text)
        assertNull(parseLearn(JSONObject("{}")))
        assertNull(parseLearn(null))
    }

    @Test fun eachPageHelpsWithItsOwnLessonsFirstAndItsWords() {
        val learn = parseLearn(learnJson)!!
        assertEquals(listOf("adding"), PageHelp.lessons(PageHelp.TRANSACTIONS, learn).map { it.id })
        assertEquals(listOf("minute", "unassigned"), PageHelp.lessons(PageHelp.BUDGET, learn).map { it.id })
        assertEquals(listOf("unassigned", "hidden"), PageHelp.words(PageHelp.BUDGET, learn).map { it.id })
        assertEquals(listOf("split"), PageHelp.words(PageHelp.TRANSACTIONS, learn).map { it.id })
    }

    @Test fun anotherPagesTourKeepsItsBarsControlsAndWhatsOnScreenBelowTheBar() {
        val stops = listOf(TourStop("add", "add", "Add."), TourStop("search", "transactions:search", "Find."), TourStop("row", "transactions:row", "Tap."))
        // The bar's foot at 250px: search is in the bar, the first row under it.
        val targets = mapOf("add" to Area(700f, 1950f, 1040f, 2080f), "transactions:search" to Area(900f, 100f, 1000f, 200f), "transactions:row" to Area(0f, 300f, 1080f, 420f))
        assertEquals(listOf("add", "search", "row"), pageStops(stops, targets, window, 250f).map { it.name })
        // A row scrolled under the bar's glass isn't on screen; the bar's own control still is.
        assertEquals(listOf("add", "search"), pageStops(stops, targets + ("transactions:row" to Area(0f, 180f, 1080f, 300f)), window, 250f).map { it.name })
        // A stop with no control here is left out.
        assertEquals(listOf("add", "search"), pageStops(stops, targets - "transactions:row", window, 250f).map { it.name })
        assertEquals(setOf("transactions:search", "accounts:add"), barTargets)
    }

    @Test fun howItAddsUpIsReadLineByLine() {
        val explained = parseExplanation(JSONObject("""{"title":"How Groceries adds up","lines":[{"label":"Carried over from last month","amount":4000},
            {"label":"Assigned this month","amount":30000},{"label":"Spent this month","amount":-26420}],"total":{"label":"Available","amount":7580},
            "says":[{"text":"{amount} left to spend.","amounts":[7580],"months":[]}],"lesson":"numbers","categoryId":"food"}"""))!!
        assertEquals(explained.total.amount, explained.lines.sumOf { it.amount })
        assertEquals(Phrase("{amount} left to spend.", listOf(7_580L)), explained.says.single())
        assertNull(explained.action)
        assertEquals("numbers", explained.lesson)
        assertNull(parseExplanation(JSONObject("""{"items":null}""")))
    }

    private val journeyJson = JSONObject("""{"milestones":[
        {"id":"accounts","title":"Add your accounts","text":"…","done":true,"action":{"kind":"addAccount","label":"Add an account"},"other":{"kind":"tick","label":"That's all of them"}},
        {"id":"assigned","title":"Assign all your money","text":"…","done":false,"action":{"kind":"assign","label":"Assign"}},
        {"id":"spending","title":"Add what you spend","text":"…","done":false,"action":{"kind":"add","label":"Add a transaction"}},
        {"id":"bent","title":"Move money between categories","text":"…","done":false,"action":{"kind":"learn","label":"How overspending works"},"lesson":"overspend"},
        {"id":"second","title":"Plan your second month","text":"…","done":false,"action":{"kind":"learn","label":"Getting a month ahead"},"lesson":"ahead"}]}""")

    @Test fun milestonesStayDoneOnceTheyHaveBeen() {
        val journey = parseJourney(journeyJson)!!
        assertEquals(1, journey.doneCount)
        assertEquals("assigned", journey.next!!.id)
        assertEquals(TipAction("tick", "That's all of them"), journey.milestones[0].other)
        assertEquals("overspend", journey.milestones[3].lesson)
        // Unassigned has since moved off 0, but it was 0 once: it stays done.
        val kept = journey.keeping(setOf("assigned", "bent"))
        assertEquals(3, kept.doneCount)
        assertEquals("spending", kept.next!!.id)
        assertNull(journey.keeping(journey.milestones.map { it.id }.toSet()).next)
        assertNull(journey.summary)
        // A budget that isn't new has none.
        assertNull(parseJourney(JSONObject("""{"items":null}""")))
    }

    @Test fun theCheckinsStepsAndClosingAreRead() {
        val checkin = parseCheckin(JSONObject("""{"steps":[
            {"id":"spending","title":"Add what you spent","detail":{"text":"Last entry 2 days ago.","amounts":[],"months":[]},"done":false,
             "action":{"kind":"add","label":"Add a transaction"},"other":{"kind":"import","label":"Import a file"}},
            {"id":"cover","title":"Fix overspending","detail":{"text":"1 category is overspent.","amounts":[],"months":[]},"done":false,"action":{"kind":"cover","label":"Move money"},"categoryId":"gifts"},
            {"id":"reconcile","title":"Check an account","detail":{"text":"…","amounts":[],"months":[]},"done":false,"action":{"kind":"reconcile","label":"Reconcile"},"accountId":"cash"},
            {"id":"assign","title":"Assign new money","detail":{"text":"All of your money has a job.","amounts":[],"months":[]},"done":true}],
            "closing":{"text":"Groceries has {amount} left for the 9 days left this month.","amounts":[7580],"months":[]}}"""))!!
        assertEquals(listOf("spending", "cover", "reconcile", "assign"), checkin.steps.map { it.id })
        assertEquals("import", checkin.steps[0].other!!.kind)
        assertEquals("gifts", checkin.steps[1].categoryId)
        assertEquals("cash", checkin.steps[2].accountId)
        assertTrue(checkin.steps[3].done)
        assertNull(checkin.steps[3].action)
        assertEquals(listOf(7_580L), checkin.closing.amounts)
    }

    @Test fun practiceShowsThePickedTaskElseTheFirstNotDoneAndGoesRound() {
        val order = listOf("assignAll", "cover", "cardBuy", "cardPay")
        assertEquals(listOf("assignAll" to true, "cover" to false), parseTasks(JSONObject("""{"items":[{"id":"assignAll","done":true},{"id":"cover","done":false}]}""")))
        assertTrue(parseTasks(JSONObject("""{"items":null}""")).isEmpty())
        assertEquals("assignAll", practiceTask(order, emptySet(), null))
        assertEquals("cover", practiceTask(order, setOf("assignAll"), null))
        // A task picked stays shown once it's done, to say what to notice.
        assertEquals("assignAll", practiceTask(order, setOf("assignAll"), "assignAll"))
        assertEquals("assignAll", practiceTask(order, emptySet(), "gone"))
        assertNull(practiceTask(order, order.toSet(), null))
        assertEquals("cardBuy", nextTask(order, setOf("assignAll", "cover"), "cover"))
        // From the last, round to the first not done.
        assertEquals("cover", nextTask(order, setOf("assignAll", "cardBuy", "cardPay"), "cardPay"))
        assertNull(nextTask(order, order.toSet(), "cardPay"))
    }

    @Test fun theReminderIsSundayAtSixOnThePhonesClock() {
        val riyadh = ZoneId.of("Asia/Riyadh")
        // A Tuesday: the coming Sunday.
        val tuesday = ZonedDateTime.of(2026, 12, 1, 9, 30, 0, 0, riyadh)
        val next = nextReminder(tuesday)
        assertEquals(DayOfWeek.SUNDAY, next.dayOfWeek)
        assertEquals(ZonedDateTime.of(2026, 12, 6, 18, 0, 0, 0, riyadh), next)
        // Sunday before six is today; at six or after, next week.
        assertEquals(ZonedDateTime.of(2026, 12, 6, 18, 0, 0, 0, riyadh), nextReminder(ZonedDateTime.of(2026, 12, 6, 17, 59, 0, 0, riyadh)))
        assertEquals(ZonedDateTime.of(2026, 12, 13, 18, 0, 0, 0, riyadh), nextReminder(ZonedDateTime.of(2026, 12, 6, 18, 0, 0, 0, riyadh)))
        // Across a change of the clocks it's still six.
        val london = ZoneId.of("Europe/London")
        val spring = nextReminder(ZonedDateTime.of(2027, 3, 26, 12, 0, 0, 0, london))
        assertEquals(18, spring.hour)
        assertEquals(28, spring.dayOfMonth)
    }

    @Test fun theReminderComesOnTheDayAndAtTheTimeChosen() {
        val riyadh = ZoneId.of("Asia/Riyadh")
        val friday = ReminderTime(DayOfWeek.FRIDAY, 7, 30)
        // Sunday evening, after its 18:00, changed to Friday morning: that Friday.
        val sunday = ZonedDateTime.of(2026, 12, 20, 19, 0, 0, 0, riyadh)
        assertEquals(ZonedDateTime.of(2026, 12, 27, 18, 0, 0, 0, riyadh), nextReminder(sunday))
        assertEquals(ZonedDateTime.of(2026, 12, 25, 7, 30, 0, 0, riyadh), nextReminder(sunday, friday))
        // At the time itself, the next week's; just before, that day's.
        assertEquals(ZonedDateTime.of(2027, 1, 1, 7, 30, 0, 0, riyadh), nextReminder(ZonedDateTime.of(2026, 12, 25, 7, 30, 0, 0, riyadh), friday))
        assertEquals(ZonedDateTime.of(2026, 12, 25, 7, 30, 0, 0, riyadh), nextReminder(ZonedDateTime.of(2026, 12, 25, 7, 29, 0, 0, riyadh), friday))
        assertEquals(ZonedDateTime.of(2026, 12, 18, 7, 30, 0, 0, riyadh), lastReminder(sunday, friday))
        // Kept as ISO numbers, Monday 1 to Sunday 7; anything missing or out of range is Sunday at 18:00.
        assertEquals(friday, ReminderTime.of(5, 7, 30))
        assertEquals(ReminderTime.STANDARD, ReminderTime.of(null, null, null))
        assertEquals(ReminderTime(DayOfWeek.SUNDAY, 18, 30), ReminderTime.of(9, 24, 30))
        assertEquals(DayOfWeek.MONDAY, ReminderTime.of(1, 0, 0).day)
    }

    @Test fun theReminderKeepsToTheClockThroughItsChanges() {
        val newYork = ZoneId.of("America/New_York")
        // Clocks forward on 14 March 2027 (02:00 to 03:00): Sunday 02:30 doesn't exist; it's 03:00.
        val skipped = ReminderTime(DayOfWeek.SUNDAY, 2, 30)
        val forward = nextReminder(ZonedDateTime.of(2027, 3, 13, 12, 0, 0, 0, newYork), skipped)
        assertEquals(java.time.Instant.parse("2027-03-14T07:00:00Z"), forward.toInstant())
        assertEquals(3, forward.hour)
        // Clocks back on 7 November 2027 (02:00 to 01:00): 01:30 comes twice, and the reminder once, at the first.
        val repeated = ReminderTime(DayOfWeek.SUNDAY, 1, 30)
        val back = nextReminder(ZonedDateTime.of(2027, 11, 6, 12, 0, 0, 0, newYork), repeated)
        assertEquals(java.time.Instant.parse("2027-11-07T05:30:00Z"), back.toInstant())
        val second = ZonedDateTime.ofInstant(java.time.Instant.parse("2027-11-07T06:30:00Z"), newYork)
        assertEquals(1, second.hour)
        assertEquals(java.time.Instant.parse("2027-11-14T06:30:00Z"), nextReminder(back, repeated).toInstant())
        assertEquals(java.time.Instant.parse("2027-11-14T06:30:00Z"), nextReminder(second, repeated).toInstant())
        // A job for the first 01:30 that runs at the second shows nothing more: it was the one due, and it's shown.
        val first = back.toInstant().toEpochMilli()
        assertFalse(reminderDue(second, repeated, first, shown = first))
        // Moved to another time zone: the same 18:00 on the new clock, still to come that Sunday in London.
        val riyadhEvening = ZonedDateTime.of(2026, 12, 20, 19, 0, 0, 0, ZoneId.of("Asia/Riyadh"))
        val london = riyadhEvening.withZoneSameInstant(ZoneId.of("Europe/London"))
        assertEquals(ZonedDateTime.of(2026, 12, 20, 18, 0, 0, 0, ZoneId.of("Europe/London")), nextReminder(london))
    }

    @Test fun aReminderJobShowsOnlyTheOneDueAndOnlyOnce() {
        val riyadh = ZoneId.of("Asia/Riyadh")
        val at = ReminderTime.STANDARD
        val six = ZonedDateTime.of(2026, 12, 20, 18, 0, 0, 0, riyadh)
        val due = six.toInstant().toEpochMilli()
        val lastWeek = six.minusWeeks(1).toInstant().toEpochMilli()
        // Its job, at the time: shown.
        assertTrue(reminderDue(six.plusSeconds(5), at, due, lastWeek))
        // Shown already: not again (a second job, or the same one run twice).
        assertFalse(reminderDue(six.plusMinutes(1), at, due, due))
        // A job from before the time was changed (it was for Friday): obsolete, shows nothing.
        assertFalse(reminderDue(six.plusSeconds(5), at, ZonedDateTime.of(2026, 12, 18, 7, 30, 0, 0, riyadh).toInstant().toEpochMilli(), lastWeek))
        // Long past (the phone was off all evening): nothing the next morning.
        assertFalse(reminderDue(six.plusHours(13), at, due, lastWeek))
        // Disabled, then enabled again after six: what's past counts as shown, so nothing comes at once; it waits for next Sunday.
        val after = six.plusMinutes(30)
        assertEquals(six, reminderTarget(after, at, shown = lastWeek))
        assertEquals(six.plusWeeks(1), reminderTarget(after, at, shown = due))
        // The phone back on within the evening, nothing shown yet: the missed one, now.
        assertEquals(six, reminderTarget(six.plusHours(2), at, shown = lastWeek))
        assertEquals(six.plusWeeks(1), reminderTarget(six.plusHours(7), at, shown = lastWeek))
    }

    @Test fun theFormsLinesSayWhatACategoryMeansThere() {
        assertTrue(refundLine("in", categorized = true, transfer = false, split = false))
        assertFalse(refundLine("out", categorized = true, transfer = false, split = false))
        assertFalse(refundLine("in", categorized = false, transfer = false, split = false))
        assertFalse(refundLine("in", categorized = true, transfer = true, split = false))
        assertFalse(refundLine("in", categorized = true, transfer = false, split = true))
        // Out of Checking to the brokerage, or seen from the brokerage, money in from Checking.
        assertTrue(leavesBudget("out", accountTracking = false, transferTracking = true))
        assertTrue(leavesBudget("in", accountTracking = true, transferTracking = false))
        // Money coming back into the budget, and moves within it, don't leave it.
        assertFalse(leavesBudget("in", accountTracking = false, transferTracking = true))
        assertFalse(leavesBudget("out", accountTracking = false, transferTracking = false))
        assertFalse(leavesBudget("out", accountTracking = true, transferTracking = true))
    }

    // The forms' tours: the transaction, account and target forms, field by field.

    private val formsJson = JSONObject("""{"tracks":[{"id":"basics","title":"Basics","lessons":[{"id":"adding","title":"Adding a purchase","summary":"…","cards":[]}]}],
        "glossary":[{"id":"transfer","term":"Transfer","text":"Between your accounts."},{"id":"payee","term":"Payee","text":"Who you paid.","lesson":"adding"},
          {"id":"memo","term":"Memo","text":"A note.","lesson":"adding"},{"id":"split","term":"Split","text":"Several categories."}],
        "tours":[{"page":"transactions","title":"Tour of Transactions","stops":[{"id":"add","text":"Add here."}]}],
        "forms":[{"page":"transaction","title":"Filling in a transaction","stops":[{"id":"amount","text":"How much."},{"id":"payee","text":"Who."},
            {"id":"category","text":"Which category."},{"id":"transfer","text":"Between your accounts."},{"id":"split","text":"Several things."},{"id":"cleared","text":"Your bank has it."}]},
          {"page":"account","title":"Adding an account","stops":[{"id":"type","text":"Budget or tracking."},{"id":"balance","text":"What's in it."},{"id":"netWorth","text":"Counted."}]},
          {"page":"target","title":"Setting a target","stops":[{"id":"behavior","text":"Four kinds."},{"id":"amount","text":"How much."},{"id":"repeat","text":"How often."},{"id":"due","text":"When."}]}],
        "tasks":[]}""")

    @Test fun theFormsToursAreReadWithEachStopOnItsField() {
        val learn = parseLearn(formsJson)!!
        assertEquals(listOf("transaction", "account", "target"), learn.forms.map { it.page })
        val transaction = learn.form(FormTours.TRANSACTION)!!
        assertEquals("Filling in a transaction", transaction.title)
        assertEquals(listOf("amount", "payee", "category", "transfer", "split", "cleared"), transaction.stops.map { it.name })
        // Android makes a transfer in the payee's list, so that stop is the payee's row.
        assertEquals(listOf("transaction:amount", "transaction:payee", "transaction:category", "transaction:payee", "transaction:split", "transaction:cleared"),
            transaction.stops.map { it.target })
        assertEquals("Between your accounts.", transaction.stops[3].text)
        assertEquals(listOf("account:type", "account:balance", "account:netWorth"), learn.form(FormTours.ACCOUNT)!!.stops.map { it.target })
        assertEquals(listOf("target:behavior", "target:amount", "target:repeat", "target:due"), learn.form(FormTours.TARGET)!!.stops.map { it.target })
        // Only the transaction form's transfer moves; a page's tour keeps its own targets.
        assertEquals("account:type", formTarget(FormTours.ACCOUNT, "type"))
        assertEquals("target:amount", formTarget(FormTours.TARGET, "amount"))
        assertEquals(listOf("add"), learn.tour("transactions")!!.stops.map { it.target })
        assertNull(learn.form("schedule"))
        // An engine from before the forms' tours has none, and the forms no ?.
        assertTrue(parseLearn(learnJson)!!.forms.isEmpty())
        assertNull(parseLearn(learnJson)!!.form(FormTours.TRANSACTION))
    }

    /** The transaction form as it opens: the amount, the first card's rows, then the second card's. */
    private val transactionForm = mapOf(
        "transaction:amount" to Area(40f, 200f, 1040f, 520f),
        "transaction:payee" to Area(40f, 560f, 1040f, 700f),
        "transaction:category" to Area(40f, 700f, 1040f, 840f),
        "transaction:cleared" to Area(40f, 1300f, 1040f, 1420f),
        // Splitting is the second card's last row, under Cleared and the flag.
        "transaction:split" to Area(40f, 1560f, 1040f, 1700f),
        FormTours.VIEW to Area(0f, 0f, 1080f, 1200f))

    @Test fun aFormsStopsGoInTheOrderItsFieldsStand() {
        val stops = parseLearn(formsJson)!!.form(FormTours.TRANSACTION)!!.stops
        // The transfer shares the payee's row and comes right after it; the split row is below Cleared here.
        assertEquals(listOf("amount", "payee", "transfer", "category", "cleared", "split"), formStops(stops, transactionForm).map { it.name })
        // Scrolled: the same order, whatever is out of sight (the tour scrolls to it).
        val scrolled = transactionForm.mapValues { (_, a) -> a.copy(top = a.top - 900f, bottom = a.bottom - 900f) }
        assertEquals(listOf("amount", "payee", "transfer", "category", "cleared", "split"), formStops(stops, scrolled).map { it.name })
        // The target form puts its amount over its kinds, unlike the engine's order.
        val target = parseLearn(formsJson)!!.form(FormTours.TARGET)!!.stops
        val targetForm = mapOf("target:amount" to Area(40f, 150f, 1040f, 300f), "target:behavior" to Area(40f, 320f, 1040f, 800f),
            "target:repeat" to Area(40f, 820f, 1040f, 900f))
        assertEquals(listOf("amount", "behavior", "repeat"), formStops(target, targetForm).map { it.name })
    }

    @Test fun aStopWhoseFieldIsntOnTheFormIsLeftOut() {
        val stops = parseLearn(formsJson)!!.form(FormTours.TRANSACTION)!!.stops
        // Split: the category's row folds away and the split's card takes its place, over Cleared.
        val split = transactionForm - "transaction:category" + ("transaction:split" to Area(40f, 760f, 1040f, 1200f)) + ("transaction:cleared" to Area(40f, 1300f, 1040f, 1420f))
        assertEquals(listOf("amount", "payee", "transfer", "split", "cleared"), formStops(stops, split).map { it.name })
        // A transfer between two budget accounts has no category and can't be split.
        assertEquals(listOf("amount", "payee", "transfer", "cleared"), formStops(stops, transactionForm - "transaction:category" - "transaction:split").map { it.name })
        // A field laid out with no size (folded away mid-animation) isn't there either.
        assertEquals(listOf("amount", "payee", "transfer", "category", "cleared"),
            formStops(stops, transactionForm + ("transaction:split" to Area(40f, 1560f, 1040f, 1560f))).map { it.name })
        // An account that counts in the budget has no net worth switch.
        val account = parseLearn(formsJson)!!.form(FormTours.ACCOUNT)!!.stops
        val budgetAccount = mapOf("account:type" to Area(40f, 300f, 1040f, 420f), "account:balance" to Area(40f, 600f, 1040f, 720f))
        assertEquals(listOf("type", "balance"), formStops(account, budgetAccount).map { it.name })
        assertEquals(listOf("type", "balance", "netWorth"), formStops(account, budgetAccount + ("account:netWorth" to Area(40f, 1100f, 1040f, 1240f))).map { it.name })
        // Maintain a balance asks neither how often nor when; reach it by a date asks when.
        val target = parseLearn(formsJson)!!.form(FormTours.TARGET)!!.stops
        val maintain = mapOf("target:amount" to Area(40f, 150f, 1040f, 300f), "target:behavior" to Area(40f, 320f, 1040f, 800f))
        assertEquals(listOf("amount", "behavior"), formStops(target, maintain).map { it.name })
        assertEquals(listOf("amount", "behavior", "due"), formStops(target, maintain + ("target:due" to Area(40f, 820f, 1040f, 900f))).map { it.name })
        // Nothing laid out, nothing to show.
        assertTrue(formStops(target, emptyMap()).isEmpty())
    }

    @Test fun aFormsTourStartsByItselfOnlyFromTheGuideOrInPracticeOnceWithTipsOn() {
        val none = emptySet<String>()
        // Opened from the first month's or the check-in's Add a transaction, or on the practice budget.
        assertTrue(formTourStarts(FormTours.TRANSACTION, fromGuide = true, practice = false, tipsOn = true, seen = none))
        assertTrue(formTourStarts(FormTours.TARGET, fromGuide = false, practice = true, tipsOn = true, seen = none))
        assertTrue(formTourStarts(FormTours.ACCOUNT, fromGuide = true, practice = true, tipsOn = true, seen = none))
        // An ordinary open never starts it: someone updating sees nothing new unasked.
        assertFalse(formTourStarts(FormTours.TRANSACTION, fromGuide = false, practice = false, tipsOn = true, seen = none))
        // Tips off in Settings: never by itself, from the guide or in practice.
        assertFalse(formTourStarts(FormTours.TRANSACTION, fromGuide = true, practice = false, tipsOn = false, seen = none))
        assertFalse(formTourStarts(FormTours.TARGET, fromGuide = false, practice = true, tipsOn = false, seen = none))
        // Once per form on this device: another form's having started doesn't count.
        assertFalse(formTourStarts(FormTours.ACCOUNT, fromGuide = true, practice = false, tipsOn = true, seen = setOf(FormTours.ACCOUNT)))
        assertFalse(formTourStarts(FormTours.TARGET, fromGuide = false, practice = true, tipsOn = true, seen = setOf(FormTours.TARGET, FormTours.ACCOUNT)))
        assertTrue(formTourStarts(FormTours.TRANSACTION, fromGuide = true, practice = false, tipsOn = true, seen = setOf(FormTours.ACCOUNT, FormTours.TARGET)))
        // What's kept: the forms whose tour has started, as the guide keeps its other lists.
        assertEquals("guide.forms", GuideMemory.FORMS)
        assertEquals(setOf(FormTours.TRANSACTION, FormTours.ACCOUNT), GuideMemory.parseIds(GuideMemory.formatIds(linkedSetOf(FormTours.TRANSACTION, FormTours.ACCOUNT))))
    }

    @Test fun eachStopIsScrolledIntoViewOnlyWhenItIsntShowingWhole() {
        val view = Area(0f, 300f, 1080f, 1500f)
        // Showing whole, clear of the edges: left where it is.
        assertEquals(0f, revealBy(Area(40f, 600f, 1040f, 740f), view, margin = 40f))
        // Below the view: brought up to a quarter of the way down the room around it, leaving the bubble room under it.
        assertEquals(1800f - (300f + (1200f - 140f) / 4), revealBy(Area(40f, 1800f, 1040f, 1940f), view, margin = 40f))
        // Partly under the bar (the view's top): scrolled back down to the same place.
        assertEquals(260f - (300f + (1200f - 140f) / 4), revealBy(Area(40f, 260f, 1040f, 400f), view, margin = 40f))
        // Touching the foot counts as not showing whole.
        assertTrue(revealBy(Area(40f, 1400f, 1040f, 1490f), view, margin = 40f) > 0f)
        // Taller than the view: its top just under the view's, a margin in.
        assertEquals(100f - (300f + 40f), revealBy(Area(40f, 100f, 1040f, 1700f), view, margin = 40f))
    }

    @Test fun aFormsBubbleKeepsToTheFormsPartOfTheSafeScreen() {
        // A sheet's overlay from 900px down, over a window whose navigation bar takes its last 120px.
        val overlay = Area(0f, 0f, 1080f, 1500f)
        val safe = Area(0f, 100f - 900f, 1080f, 2400f - 120f - 900f)
        assertEquals(Area(0f, 0f, 1080f, 1380f), overlay.within(safe))
        // A page's overlay over the whole window keeps the window's safe area, as before.
        assertEquals(Area(0f, 100f, 1080f, 2280f), Area(0f, 0f, 1080f, 2400f).within(Area(0f, 100f, 1080f, 2280f)))
        assertTrue(Area(0f, 0f, 100f, 100f).within(Area(200f, 200f, 300f, 300f)).isEmpty)
    }

    @Test fun theTransactionsPagesWordsIncludeThePayeeAndTheMemo() {
        val learn = parseLearn(formsJson)!!
        assertEquals(listOf("transfer", "payee", "memo", "split"), PageHelp.words(PageHelp.TRANSACTIONS, learn).map { it.id })
    }

    @Test fun moneyMovedBetweenTwoCategoriesBendsThePlanHoweverItWasMoved() {
        fun moves(json: String) = org.json.JSONArray(json)
        // A move from Fun to Groceries: one category gave, another took (the move sheet, a tip's or the check-in's Move money, the assistant).
        assertTrue(movedBetweenCategories(moves("""[{"kind":"move","month":"2026-12","changes":[{"categoryId":"fun","amount":-4000},{"categoryId":"food","amount":4000}]}]""")))
        // Assigning from Unassigned, or taking back to it, moves one category only.
        assertFalse(movedBetweenCategories(moves("""[{"kind":"move","changes":[{"categoryId":"food","amount":4000}]},{"kind":"assign","changes":[{"categoryId":"fun","amount":-500}]}]""")))
        // Quick assign can raise one and lower another in one go; that's filling targets, not bending the plan.
        assertFalse(movedBetweenCategories(moves("""[{"kind":"quickAssign","changes":[{"categoryId":"a","amount":-100},{"categoryId":"b","amount":100}]}]""")))
        assertFalse(movedBetweenCategories(moves("[]")))
        assertFalse(movedBetweenCategories(null))
    }

    @Test fun theFirstMonthTellsTheEngineItsTicksAndTheMilestonesKeptDone() {
        // The app's own ticks first, then what this device keeps done, once each.
        assertEquals(listOf("accounts", "moved", "assigned", "spending"), journeyTicks(linkedSetOf("accounts", "moved"), linkedSetOf("accounts", "assigned", "spending")))
        assertEquals(listOf("second"), journeyTicks(emptySet(), linkedSetOf("second", " ")))
        assertTrue(journeyTicks(emptySet(), emptySet()).isEmpty())
    }

    @Test fun finishingHowBudgetingWorksIsToldToTheTipsAsMinuteDone() {
        // Not finished yet: just the tips seen.
        assertEquals(listOf("welcome"), tipSeen(linkedSetOf("welcome"), linkedSetOf("numbers")))
        // Finished here (the first screen or Learn): the welcome then leads with the tour.
        assertEquals(listOf("overspent", "minuteDone"), tipSeen(linkedSetOf("overspent"), linkedSetOf("minute")))
        assertEquals(listOf("minuteDone"), tipSeen(emptySet(), linkedSetOf("numbers", "minute")))
        // Said once, however it's kept.
        assertEquals(listOf("minuteDone"), tipSeen(linkedSetOf("minuteDone"), linkedSetOf("minute")))
    }

    @Test fun budgetShowsOneGuideCardAtATime() {
        // Practice: its bar alone, whatever else there'd be.
        assertEquals(GuideCard.Practice, guideCard(practicing = true, tipDue = true, firstMonth = true))
        // A tip that's due comes before the first month's card, which waits for it to be closed or followed.
        assertEquals(GuideCard.Tip, guideCard(practicing = false, tipDue = true, firstMonth = true))
        assertEquals(GuideCard.FirstMonth, guideCard(practicing = false, tipDue = false, firstMonth = true))
        assertEquals(GuideCard.Tip, guideCard(practicing = false, tipDue = true, firstMonth = false))
        assertNull(guideCard(practicing = false, tipDue = false, firstMonth = false))
    }
}
