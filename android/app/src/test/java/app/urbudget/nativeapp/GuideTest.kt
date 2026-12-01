package app.urbudget.nativeapp

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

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
}
