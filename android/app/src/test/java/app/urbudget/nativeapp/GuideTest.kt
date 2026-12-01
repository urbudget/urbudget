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
            "action":{"kind":"cover","label":"Cover it"},"amount":5000,"categoryId":"food"}"""))!!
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
        "tasks":[{"id":"assignAll","title":"Give every unit a job","hint":"Assign.","done":"All of it has a job."}]}""")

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
        {"id":"accounts","title":"Your money is in","text":"…","done":true,"action":{"kind":"addAccount","label":"Add an account"},"other":{"kind":"tick","label":"That's all of them"}},
        {"id":"assigned","title":"All of it has a job","text":"…","done":false,"action":{"kind":"assign","label":"Assign"}},
        {"id":"spending","title":"Spending gets in","text":"…","done":false,"action":{"kind":"add","label":"Add a transaction"}},
        {"id":"bent","title":"The plan bent","text":"…","done":false,"action":{"kind":"learn","label":"How overspending works"},"lesson":"overspend"},
        {"id":"second","title":"A second month","text":"…","done":false,"action":{"kind":"learn","label":"Getting a month ahead"},"lesson":"ahead"}]}""")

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
            {"id":"spending","title":"Bring in what you spent","detail":{"text":"Last entry 2 days ago.","amounts":[],"months":[]},"done":false,
             "action":{"kind":"add","label":"Add a transaction"},"other":{"kind":"import","label":"Import a file"}},
            {"id":"cover","title":"Cover what's red","detail":{"text":"1 category is overspent.","amounts":[],"months":[]},"done":false,"action":{"kind":"cover","label":"Cover it"},"categoryId":"gifts"},
            {"id":"reconcile","title":"Check an account","detail":{"text":"…","amounts":[],"months":[]},"done":false,"action":{"kind":"reconcile","label":"Reconcile"},"accountId":"cash"},
            {"id":"assign","title":"Give new money its jobs","detail":{"text":"All of your money has a job.","amounts":[],"months":[]},"done":true}],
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
}
