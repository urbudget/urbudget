package app.urbudget.nativeapp

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** How one page's loads, failures and its own content come together (PageSlot), and a press on held content (HeldPress). */
class PageSlotTest {
    private val october = "2026-10"
    private val first = listOf<Any?>("visit 1")
    private val second = listOf<Any?>("visit 2")

    @Test
    fun aFailedRefreshLeavesTheLastGoodContentLiveWithItsError() {
        val keep = PageKeep()
        val slot = PageSlot(keep, "bank")
        slot.ask(october, first)
        slot.loaded(slot.start(october, first)!!, october, first, "status")
        slot.ask(october, second)
        slot.start(october, second)
        slot.failed(october, second, "offline")
        assertEquals("status", slot.shown()?.value)
        assertEquals("offline", slot.error())
        // It isn't being replaced any more: its Retry, and the rest of it, take taps.
        assertFalse(slot.held())
    }

    @Test
    fun anOldPutAfterTheKeysMovedOnNeverLeavesThePageHeld() {
        val keep = PageKeep()
        val slot = PageSlot(keep, "cloud")
        slot.ask(october, first)
        slot.loaded(slot.start(october, first)!!, october, first, "status 1")
        // An action sets out while the page asks for the first keys...
        val asked = first
        // ...the page comes back into view and asks again...
        slot.ask(october, second)
        val load = slot.start(october, second)!!
        // ...and the action's answer lands, for the keys it set out with.
        slot.put(october, asked, "answer")
        slot.loaded(load, october, second, "status 2")
        assertTrue(slot.current())
        assertEquals("status 2", slot.shown()?.value)
    }

    @Test
    fun tryAgainLoadsTheSameContentAnew() {
        val slot = PageSlot(PageKeep(), "bank")
        slot.ask(october, first)
        val load = slot.start(october, first)!!
        slot.failed(october, first, "offline")
        assertEquals("offline", slot.error())
        assertFalse(slot.loading())
        val before = slot.attempt
        slot.retry()
        assertEquals(before + 1, slot.attempt)
        assertEquals(null, slot.error())
        assertTrue(slot.loading())
        slot.loaded(slot.start(october, first) ?: load, october, first, "status")
        assertTrue(slot.current())
    }

    @Test
    fun anAnswerPutForWhatsAskedNowIsKeptOverTheLoadThatWasUnderWay() {
        val slot = PageSlot(PageKeep(), "cloud")
        slot.ask(october, first)
        val load = slot.start(october, first)!!
        assertTrue(slot.put(october, first, "after sync now"))
        slot.loaded(load, october, first, "read before it")
        assertEquals("after sync now", slot.shown()?.value)
        assertTrue(slot.current())
    }

    @Test
    fun aPageThatStepsStaysOnTheMonthItLeavesWholeUntilTheNextIsReady() {
        val november = "2026-11"
        val slot = PageSlot(PageKeep(), "budget", steps = { _, _ -> true })
        slot.ask(november, first)
        slot.loaded(slot.start(november, first)!!, november, first, "november rows")
        // Stepping to a month that hasn't been worked out: November stays, named as November, taking no taps.
        slot.ask(october, first)
        assertEquals("november rows", slot.shown()?.value)
        assertEquals(november, slot.shownScope())
        assertTrue(slot.held())
        assertTrue(slot.loading())
        val load = slot.start(october, first)!!
        assertEquals("november rows", slot.shown()?.value)
        // October's rows and name come together.
        slot.loaded(load, october, first, "october rows")
        assertEquals("october rows", slot.shown()?.value)
        assertEquals(october, slot.shownScope())
        assertTrue(slot.current())
    }

    @Test
    fun aPageThatDoesntStepShowsNothingOfTheMonthItLeft() {
        val november = "2026-11"
        val slot = PageSlot(PageKeep(), "reports")
        slot.ask(november, first)
        slot.loaded(slot.start(november, first)!!, november, first, "november figures")
        slot.ask(october, first)
        assertNull(slot.shown())
        assertEquals(october, slot.shownScope())
        slot.start(october, first)
        assertNull(slot.shown())
    }

    @Test
    fun aStepThatFailsLeavesThePageOnTheNewMonthWithWhy() {
        val november = "2026-11"
        val slot = PageSlot(PageKeep(), "budget", steps = { _, _ -> true })
        slot.ask(november, first)
        slot.loaded(slot.start(november, first)!!, november, first, "november rows")
        slot.ask(october, first)
        slot.start(october, first)
        slot.failed(october, first, "no totals")
        assertNull(slot.shown())
        assertEquals(october, slot.shownScope())
        assertEquals("no totals", slot.error())
        // Trying again doesn't bring November back meanwhile.
        slot.retry()
        slot.start(october, first)
        assertNull(slot.shown())
        assertTrue(slot.loading())
    }

    @Test
    fun aPageStepsOnlyWhereItsStepsAllow() {
        val novemberEnglish = "2026-11" to "en"
        val octoberArabic = "2026-10" to "ar"
        val slot = PageSlot(PageKeep(), "budget", steps = { from, to -> (from as Pair<*, *>).second == (to as Pair<*, *>).second })
        slot.ask(novemberEnglish, first)
        slot.loaded(slot.start(novemberEnglish, first)!!, novemberEnglish, first, "november in English")
        // Another language's words never stand in, even whole.
        slot.ask(octoberArabic, first)
        assertNull(slot.shown())
        slot.start(octoberArabic, first)
        assertNull(slot.shown())
    }

    @Test
    fun aPressThatScrollsKeepsItsFling() {
        val press = HeldPress(slop = 8f)
        press.down(100f, 100f)
        press.move(100f, 60f)
        press.move(100f, 20f)
        // The up ends a drag: it's left to the list, which flings with it.
        assertFalse(press.consumeUp())
    }

    @Test
    fun aTapOnHeldContentIsKeptFromIt() {
        val press = HeldPress(slop = 8f)
        press.down(100f, 100f)
        press.move(103f, 102f)
        assertTrue(press.consumeUp())
        assertNotNull(press)
    }
}
