package app.urbudget.nativeapp

import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class PageKeepTest {
    private val october = "2026-10"
    private val november = "2026-11"
    private val snapshot = Any()
    private val edited = Any()

    @Test
    fun aPageComeBackToOpensOnWhatItShowedForTheSameScope() {
        val keep = PageKeep()
        keep.put("budget", Kept(october, listOf(snapshot), "october rows"))
        val shown = pageShown(null, keep["budget", october], october, listOf(snapshot))
        assertEquals("october rows", shown?.value)
        assertTrue(shown!!.isFor(october, listOf(snapshot)))
    }

    @Test
    fun anotherScopesContentIsNeverHandedBackNorKeptOnScreen() {
        val keep = PageKeep()
        keep.put("budget", Kept(october, listOf(snapshot), "october rows"))
        assertNull(keep["budget", november])
        // On screen for October, asked for November: gone in that frame, rather than standing in.
        val onScreen = Kept(october, listOf(snapshot), "october rows")
        assertNull(pageShown(onScreen, keep["budget", november], november, listOf(snapshot)))
    }

    @Test
    fun anEarlierSnapshotOfTheSameScopeIsHeldUntilTheNewIsReady() {
        val held = Kept(october, listOf(snapshot), "before the edit")
        val shown = pageShown(held, null, october, listOf(edited))
        assertSame(held, shown)
        assertFalse(shown!!.isFor(october, listOf(edited)))
    }

    @Test
    fun whatsExactlyForTheKeysWinsOverWhatsHeld() {
        val held = Kept(october, listOf(snapshot), "before the edit")
        val ahead = Kept(october, listOf(edited), "worked out ahead")
        assertSame(ahead, pageShown(held, ahead, october, listOf(edited)))
        assertSame(held, pageShown(held, ahead, october, listOf(snapshot)))
    }

    @Test
    fun aFewScopesAreKeptForEachPageTheOldestGoingFirst() {
        val keep = PageKeep(scopesPerPage = 2)
        keep.put("register", Kept("a", emptyList(), 1))
        keep.put("register", Kept("b", emptyList(), 2))
        keep.put("register", Kept("a", emptyList(), 3))
        keep.put("register", Kept("c", emptyList(), 4))
        assertEquals(3, keep["register", "a"]?.value)
        assertNull(keep["register", "b"])
        assertEquals(4, keep["register", "c"]?.value)
    }

    @Test
    fun openingAnotherBudgetForgetsEverything() {
        val keep = PageKeep()
        keep.put("accounts", Kept(null, emptyList(), "accounts"))
        keep.put("budget", Kept(october, emptyList(), "rows"))
        keep.forget()
        assertNull(keep["accounts", null])
        assertNull(keep["budget", october])
    }

    @Test
    fun aDerivedValueIsMadeOnceForEachSnapshot() {
        val keep = PageKeep()
        var builds = 0
        repeat(3) { keep.derived("index", snapshot) { ++builds } }
        assertEquals(1, builds)
        assertEquals(2, keep.derived("index", edited) { ++builds })
        // Only the latest snapshot's is kept.
        assertEquals(3, keep.derived("index", snapshot) { ++builds })
    }

    @Test
    fun warmingWaitsForTheAppToSettleThenRunsOnceForTheScope() = runTest {
        val (warmer, keep) = warmer()
        var loads = 0
        warmer.warm("overview", october, listOf(snapshot)) { loads++; "cards" }
        advanceTimeBy(1_499); runCurrent()
        assertEquals(0, loads)
        advanceTimeBy(1); runCurrent()
        assertEquals(1, loads)
        assertEquals("cards", keep["overview", october]?.value)
        assertTrue(keep["overview", october]!!.isFor(october, listOf(snapshot)))
        // Asked again for the same scope, after an edit or not: nothing more is worked out.
        warmer.warm("overview", october, listOf(edited)) { loads++; "again" }
        settle()
        assertEquals(1, loads)
        assertEquals("cards", keep["overview", october]?.value)
    }

    @Test
    fun warmingWaitsWhileAPageInFrontIsWorking() = runTest {
        val (warmer, keep) = warmer()
        warmer.front(true)
        warmer.warm("accounts", null, listOf(snapshot)) { "ahead" }
        advanceTimeBy(5_000); runCurrent()
        assertNull(keep["accounts", null])
        warmer.front(false)
        advanceTimeBy(300); runCurrent()
        assertEquals("ahead", keep["accounts", null]?.value)
    }

    @Test
    fun aScopeAlreadyKeptNeedsNoWarming() = runTest {
        val (warmer, keep) = warmer()
        keep.put("accounts", Kept(null, listOf(snapshot), "from a visit"))
        var loads = 0
        warmer.warm("accounts", null, listOf(edited)) { loads++; "ahead" }
        settle()
        assertEquals(0, loads)
        assertEquals("from a visit", keep["accounts", null]?.value)
    }

    @Test
    fun anotherScopeCancelsTheLastOnesWork() = runTest {
        val (warmer, keep) = warmer()
        val loaded = mutableListOf<String>()
        warmer.warm("overview", october, listOf(snapshot)) { loaded += october; october }
        advanceTimeBy(1_000); runCurrent()
        warmer.warm("overview", november, listOf(snapshot)) { loaded += november; november }
        settle()
        assertEquals(listOf(november), loaded)
        assertNull(keep["overview", october])
        assertEquals(november, keep["overview", november]?.value)
    }

    @Test
    fun askingAgainWhileWaitingStartsTheWaitOverWithTheNewerWork() = runTest {
        val (warmer, keep) = warmer()
        warmer.warm("accounts", null, listOf(snapshot)) { "before the edit" }
        advanceTimeBy(1_000); runCurrent()
        warmer.warm("accounts", null, listOf(edited)) { "after the edit" }
        advanceTimeBy(1_000); runCurrent()
        assertNull(keep["accounts", null])
        advanceTimeBy(500); runCurrent()
        assertEquals("after the edit", keep["accounts", null]?.value)
        assertTrue(keep["accounts", null]!!.isFor(null, listOf(edited)))
    }

    @Test
    fun anOpenPageStopsTheWarmingOfWhatItShowsButNotOfOtherScopes() = runTest {
        val (warmer, keep) = warmer()
        warmer.warm("budget", november, listOf(snapshot), lane = "budget:after") { "november" }
        warmer.warm("budget", october, listOf(snapshot), lane = "budget:before") { "october" }
        warmer.stop("budget", october)
        assertFalse(warmer.waiting("budget:before"))
        assertTrue(warmer.waiting("budget:after"))
        settle()
        assertNull(keep["budget", october])
        assertEquals("november", keep["budget", november]?.value)
    }

    @Test
    fun lanesLetOnePageBeWarmedForMoreThanOneScope() = runTest {
        val (warmer, keep) = warmer()
        warmer.warm("budget", october, listOf(snapshot), lane = "budget:before") { "october" }
        warmer.warm("budget", november, listOf(snapshot), lane = "budget:after") { "november" }
        settle()
        assertEquals("october", keep["budget", october]?.value)
        assertEquals("november", keep["budget", november]?.value)
    }

    @Test
    fun aFailedWarmingKeepsNothingAndIsTriedAgain() = runTest {
        val (warmer, keep) = warmer()
        warmer.warm("overview", october, listOf(snapshot)) { error("offline") }
        settle()
        assertNull(keep["overview", october])
        assertFalse(warmer.waiting("overview"))
        warmer.warm("overview", october, listOf(snapshot)) { "cards" }
        settle()
        assertEquals("cards", keep["overview", october]?.value)
    }

    @Test
    fun anotherBudgetCancelsAllWarmingAndForgetsWhatWasDone() = runTest {
        val (warmer, keep) = warmer()
        var loads = 0
        warmer.warm("overview", october, listOf(snapshot)) { loads++; "cards" }
        settle()
        warmer.warm("accounts", null, listOf(snapshot)) { loads++; "accounts" }
        keep.forget(); warmer.forget()
        settle()
        assertEquals(1, loads)
        assertNull(keep["accounts", null])
        // The new budget's overview is worked out afresh, though it's the same month.
        warmer.warm("overview", october, listOf(edited)) { loads++; "new budget's cards" }
        settle()
        assertEquals(2, loads)
        assertEquals("new budget's cards", keep["overview", october]?.value)
    }

    @Test
    fun aFailedRefreshKeepsTheLastGoodContentAndSaysSoOnlyForWhatFailed() {
        val good = Kept(october, listOf(snapshot), "last good rows")
        val failure = PageFailure(october, listOf(edited), "offline")
        assertSame(good, pageShown(good, null, october, listOf(edited)))
        assertEquals("offline", failure.saidFor(october, listOf(edited)))
        // Not for the snapshot before it, nor another month: those didn't fail.
        assertNull(failure.saidFor(october, listOf(snapshot)))
        assertNull(failure.saidFor(november, listOf(edited)))
        assertNull(null.saidFor(october, listOf(edited)))
    }

    @Test
    fun theFirstContentAndANewScopeAreDrawnAfreshButLaterChangesAreNot() {
        val generations = Generations()
        val waiting = generations.of(october, empty = true)
        // The first content comes under a new generation: it just shows, rather than fading in.
        val first = generations.of(october, empty = false)
        assertFalse(waiting == first)
        // A refresh, an edit, a search: the same generation, so rows fade and slide.
        assertEquals(first, generations.of(october, empty = false))
        // Another month: a new one, so October's rows don't fade out under November's heading.
        assertFalse(first == generations.of(november, empty = false))
    }

    @Test
    fun aPageThatNamesItsItemsKeepsItsContentAcrossAScopeChangeOnlyWhenNoneWouldGo() {
        val generations = Generations()
        val october = generations.of(this.october, empty = false, items = setOf("unassigned", "rent", "food"))
        // November has every row October had (and a notice of its own): its figures move in place.
        val november = generations.of(this.november, empty = false, items = setOf("unassigned", "rent", "food", "overspent"))
        assertEquals(october, november)
        // December lacks November's notice: drawn afresh, so the notice doesn't fade out under December's name.
        val december = generations.of("2026-12", empty = false, items = setOf("unassigned", "rent", "food"))
        assertFalse(november == december)
        // A month not yet worked out is drawn afresh, whatever it will hold.
        assertFalse(december == generations.of("2027-01", empty = true, items = null))
    }

    @Test
    fun keptContentForOtherChoicesNeverShowsWhenAPageOpensButAnotherSnapshotDoes() {
        val budget = org.json.JSONObject()
        val edited = org.json.JSONObject()
        val kept = Kept("account", listOf(pageKey(budget), "search: rent"), "rent lines")
        // Opened with no search: the lines kept for a search aren't this register's.
        assertNull(pageShown(null, kept, "account", listOf(pageKey(edited), "")))
        // Opened with the same search after an edit: they stand in, held, while the new ones are worked out.
        val shown = pageShown(null, kept, "account", listOf(pageKey(edited), "search: rent"))
        assertSame(kept, shown)
        assertFalse(shown!!.isFor("account", listOf(pageKey(edited), "search: rent")))
        // Within a visit the last lines stay while a new search is worked out.
        assertSame(kept, pageShown(kept, null, "account", listOf(pageKey(edited), "search: food")))
    }

    @Test
    fun aSnapshotKeyIsTheSnapshotByIdentityAndDoesntKeepItAlive() {
        val budget = org.json.JSONObject()
        assertEquals(pageKey(budget), pageKey(budget))
        assertFalse(pageKey(budget) == pageKey(org.json.JSONObject()))
        assertEquals(Fresh.of(3), Fresh.of(3))
        assertTrue(sameChoices(listOf(Fresh.of(1), "a"), listOf(Fresh.of(2), "a")))
        assertFalse(sameChoices(listOf(Fresh.of(1), "a"), listOf(Fresh.of(1), "b")))
        var collected: Any? = org.json.JSONObject()
        val key = pageKey(collected)
        val reference = java.lang.ref.WeakReference(collected)
        collected = null
        repeat(10) { System.gc(); if (reference.get() == null) return@repeat }
        assertNull("a kept key let its snapshot go", reference.get())
        assertFalse(key == pageKey(org.json.JSONObject()))
    }

    @Test
    fun aFigureRollsOnlyWithinAMonthAndAMonthsNameComesInFromItsSide() {
        // An edit within November rolls the Unassigned figure; stepping to October draws October's at once.
        assertTrue(figureMoves(november, november))
        assertFalse(figureMoves(november, october))
        assertEquals(-1, slideWay(november, october, rtl = false))
        assertEquals(1, slideWay(october, november, rtl = false))
        assertEquals(1, slideWay(november, october, rtl = true))
        assertEquals(0, slideWay(october, october, rtl = false))
    }

    @Test
    fun quickWorkSaysNothingAndSlowWorkSaysSoOnlyAfterTheQuietTime() = runTest {
        val said = mutableListOf<Boolean>()
        val quick = backgroundScope.launch { sayWhenSlow(true, 250) { said += it } }
        advanceTimeBy(249); runCurrent()
        quick.cancel()
        assertEquals(listOf(false), said)
        said.clear()
        backgroundScope.launch { sayWhenSlow(true, 250) { said += it } }
        advanceTimeBy(250); runCurrent()
        assertEquals(listOf(false, true), said)
        said.clear()
        sayWhenSlow(false, 250) { said += it }
        assertEquals(listOf(false), said)
    }

    /** Long enough for any warming asked for to wait and run (the test's clock skips the wait). */
    private fun TestScope.settle() { advanceTimeBy(5_000); runCurrent() }

    @Test
    fun onlyOneWarmingRunsAtATimeAndItsQueriesAreMarkedAsWorkAhead() = runTest {
        val (warmer, keep) = warmer()
        var running = 0
        var most = 0
        var marked = true
        for (lane in listOf("a", "b", "c")) warmer.warm("page:$lane", october, listOf(snapshot), lane = lane) {
            marked = marked && kotlin.coroutines.coroutineContext[BackgroundWork] != null
            running++; most = maxOf(most, running)
            kotlinx.coroutines.delay(100)
            running--
            lane
        }
        settle()
        assertEquals(1, most)
        assertTrue(marked)
        assertEquals("c", keep["page:c", october]?.value)
    }

    @Test
    fun aLaneWaitingForAnotherScopeIsGivenUpEvenWhenTheNewScopeIsAlreadyKept() = runTest {
        val (warmer, keep) = warmer()
        var loads = 0
        warmer.warm("budget", october, listOf(snapshot), lane = "after") { loads++; "october" }
        keep.put("budget", Kept(november, listOf(snapshot), "kept november"))
        warmer.warm("budget", november, listOf(snapshot), lane = "after") { loads++; "november" }
        assertFalse(warmer.waiting("after"))
        settle()
        assertEquals(0, loads)
    }

    private fun TestScope.warmer(): Pair<PageWarmer, PageKeep> {
        val keep = PageKeep()
        return PageWarmer(backgroundScope, keep, worker = StandardTestDispatcher(testScheduler)) to keep
    }
}
