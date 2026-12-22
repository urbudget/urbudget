package app.urbudget.nativeapp.ui

import app.urbudget.nativeapp.AmountPrivacy
import app.urbudget.nativeapp.search.SearchDestination
import app.urbudget.nativeapp.search.SearchRoute
import app.urbudget.nativeapp.search.SearchScope
import app.urbudget.nativeapp.search.SearchService
import app.urbudget.nativeapp.search.SearchWire
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runCurrent
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDate

/**
 * One window's search (Request 57): stale replies never shown, Back's order, the cover and its
 * minute in the background, a budget switch ending the session, reveals one field at a time, and the
 * way back from a result. The engine is a typed stand-in answering in the contract's shapes.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class SearchControllerTest {
    private val dispatcher = StandardTestDispatcher()
    private val test = TestScope(dispatcher)
    private var now = 0L

    private class Engine : SearchService {
        val calls = ArrayList<String>()
        var key = 0
        /** The context key replies carry: a test sets another to make them stale. */
        var replyKey: String? = null
        var lastRequest: JSONObject? = null
        /** The context the last query was asked in. */
        var lastContext: JSONObject? = null
        override fun call(method: String, params: JSONObject): Any? {
            calls += method
            return when (method) {
                "search_open", "search_refresh" -> JSONObject().put("session", "s1").put("contextKey", "k${++key}").put("languageEpoch", 1).put("budget", "complete")
                "search_query" -> {
                    val request = params.getJSONObject("request").also { lastRequest = it }
                    lastContext = params.getJSONObject("context")
                    JSONObject().put("contract", SearchWire.CONTRACT).put("session", "s1").put("request", request.getLong("request")).put("contextKey", replyKey ?: "k$key")
                        .put("languageEpoch", 1).put("interpretation", JSONObject().put("catalogVersion", 1))
                        .put("best", JSONObject().put("key", "category:food").put("kind", "category").put("reason", "words").put("title", "Groceries")
                            .put("fields", JSONObject().put("categoryId", "food")).put("destination", JSONObject().put("key", "budget.category").put("args", JSONObject().put("categoryId", "food"))))
                        .put("groups", JSONArray()).put("sources", JSONArray().put(JSONObject().put("source", "budget").put("state", "complete")))
                }
                "search_resolve" -> JSONObject().put("valid", true).put("destination", params.getJSONObject("destination"))
                "search_close", "search_sources" -> JSONObject.NULL
                else -> throw UnsupportedOperationException("Unknown native service command: $method")
            }
        }
    }

    private fun controller(engine: Engine) = SearchController(test, { engine }, { now }, dispatcher).apply {
        placeChanged(SearchPlace(budgetId = "budget-a", revision = "t1", month = "2026-12", page = "budget", access = "open"), "local")
    }

    @After fun showAmounts() { AmountPrivacy.load(false) }

    /** A category's Available reads as the budget writes it: no "+", red below zero, plain otherwise; a transaction's amount is signed. */
    @Test fun aCategorysAvailableIsUnsignedAndRedOnlyBelowZero() {
        assertEquals(app.urbudget.nativeapp.Money.exact(12_000, "SAR") to FigureTone.Plain, hitFigure(12_000, "SAR", available = true))
        assertFalse(hitFigure(12_000, "SAR", available = true).first.contains("+"))
        assertEquals(FigureTone.Plain, hitFigure(0, "SAR", available = true).second)
        assertEquals(app.urbudget.nativeapp.Money.exact(-500, "SAR") to FigureTone.Negative, hitFigure(-500, "SAR", available = true))
        assertEquals(app.urbudget.nativeapp.Money.exactSigned(12_000, "SAR") to FigureTone.Positive, hitFigure(12_000, "SAR", available = false))
        assertEquals(FigureTone.Plain, hitFigure(-500, "SAR", available = false).second)
    }

    @Test fun aReplyBoundToAnotherContextNeverShows() {
        val engine = Engine()
        val search = controller(engine)
        search.show("gro")
        test.advanceUntilIdle()
        assertNotNull(search.page)
        engine.replyKey = "k-old"
        search.type("groc")
        test.advanceUntilIdle()
        assertEquals("the earlier page stays; the stale one never shows", 1L, search.page!!.request)
    }

    @Test fun typingSettlesBeforeAsking() {
        val engine = Engine()
        val search = controller(engine)
        search.show("")
        test.advanceUntilIdle()
        search.type("g"); search.type("gr"); search.type("gro")
        test.advanceUntilIdle()
        assertEquals("gro", engine.lastRequest!!.getString("text"))
        assertEquals(2, engine.calls.count { it == "search_query" })
    }

    @Test fun backHidesTheKeyboardThenRelatedThenTheGroupThenCloses() {
        val engine = Engine()
        val search = controller(engine)
        search.show("gro")
        test.advanceUntilIdle()
        search.related = "category:food"; search.expanded = "categories"
        search.back(keyboard = true)
        assertEquals("category:food", search.related)
        search.back(keyboard = false)
        assertNull(search.related)
        assertEquals("categories", search.expanded)
        search.back(keyboard = false)
        assertNull(search.expanded)
        assertTrue(search.shown)
        search.back(keyboard = false)
        test.advanceUntilIdle()
        assertFalse(search.shown)
        assertEquals("", search.text)
        assertTrue("closing releases the session", "search_close" in engine.calls)
    }

    @Test fun theCoverGoesUpOnLeavingAndExpiresAfterAMinute() {
        val engine = Engine()
        val search = controller(engine)
        search.show("gro")
        test.advanceUntilIdle()
        search.leave()
        assertTrue(search.covered)
        test.advanceTimeBy(60_000); test.runCurrent()
        assertTrue("still kept at a minute", search.shown)
        test.advanceTimeBy(2); test.runCurrent(); test.advanceUntilIdle()
        assertFalse(search.shown)
        assertNull(search.page)
        assertTrue("search_close" in engine.calls)
    }

    @Test fun comingBackWithinAMinuteRefreshesBeforeUncovering() {
        val engine = Engine()
        val search = controller(engine)
        search.show("gro")
        test.advanceUntilIdle()
        search.leave()
        now += 30_000
        test.advanceTimeBy(30_000)
        search.resume("budget-a", "local")
        assertTrue("covered until refreshed", search.covered)
        test.advanceUntilIdle()
        assertFalse(search.covered)
        assertTrue(search.shown)
        assertEquals("gro", search.text)
        assertTrue("search_refresh" in engine.calls)
    }

    @Test fun comingBackAfterAMinuteOrToAnotherBudgetEnds() {
        val engine = Engine()
        val search = controller(engine)
        search.show("gro")
        test.advanceUntilIdle()
        search.leave()
        now += 61_000
        search.resume("budget-a", "local")
        test.advanceUntilIdle()
        assertFalse(search.shown)
        assertEquals("", search.text)
        val other = controller(Engine())
        other.show("gro")
        test.advanceUntilIdle()
        other.leave()
        other.resume("budget-b", "local")
        test.advanceUntilIdle()
        assertFalse(other.shown)
    }

    @Test fun anotherBudgetOrProfileEndsTheSession() {
        val engine = Engine()
        val search = controller(engine)
        search.show("gro")
        test.advanceUntilIdle()
        search.placeChanged(SearchPlace(budgetId = "budget-b", revision = "t9", access = "open"), "local")
        test.advanceUntilIdle()
        assertFalse(search.shown)
        assertNull(search.page)
        assertTrue("search_close" in engine.calls)
    }

    @Test fun aNewRevisionRefreshesTheResults() {
        val engine = Engine()
        val search = controller(engine)
        search.show("gro")
        test.advanceUntilIdle()
        search.placeChanged(SearchPlace(budgetId = "budget-a", revision = "t2", month = "2026-12", page = "budget", access = "open"), "local")
        test.advanceUntilIdle()
        assertTrue(search.shown)
        assertEquals(1, engine.calls.count { it == "search_refresh" })
        assertEquals("t2", search.context().budget!!.token)
    }

    @Test fun hiddenAmountsAreInTheContextAndRevealsAreOneFieldUntilLeaving() {
        AmountPrivacy.load(true)
        val search = controller(Engine())
        search.show("gro")
        test.advanceUntilIdle()
        assertTrue(search.context().hideAmounts)
        assertFalse(search.revealedAt("category:food:amount"))
        search.reveal("category:food:amount")
        assertTrue(search.revealedAt("category:food:amount"))
        assertFalse("one field only", search.revealedAt("category:home:amount"))
        search.leave()
        assertFalse("reveals end as the app goes away", search.revealedAt("category:food:amount"))
    }

    @Test fun aResultStepsAsideAndBackRestoresTheSearch() {
        val engine = Engine()
        val search = controller(engine)
        search.show("gro", SearchScope.Budget)
        test.advanceUntilIdle()
        search.expanded = "categories"
        search.open(SearchDestination("budget.category", JSONObject().put("categoryId", "food")))
        test.advanceUntilIdle()
        val request = search.route!!
        assertEquals(SearchRoute.Budget("category", "food", null, "main"), request.route)
        assertFalse(search.shown)
        assertTrue(search.returning)
        search.opened(request)
        assertNull(search.route)
        search.comeBack()
        test.advanceUntilIdle()
        assertTrue(search.shown)
        assertEquals("gro" to SearchScope.Budget, search.text to search.scopeChoice)
        assertEquals("categories", search.expanded)
    }

    @Test fun undoFoundBySearchOnlyAsks() {
        val search = controller(Engine())
        search.show("undo")
        test.advanceUntilIdle()
        search.open(SearchDestination("budget.undo", JSONObject()))
        test.advanceUntilIdle()
        assertEquals("undo", search.confirm)
        assertNull("nothing runs from the result", search.route)
    }

    // S12: crossing local midnight. Open, a query is asked on the 17th; at midnight the session takes the
    // 18th, and the reply to the request made on the 17th is refused. Asleep past midnight, the next
    // query refreshes first.
    @Test fun midnightRefreshesTheDayAndRefusesTheDayBeforesReply() {
        val engine = Engine()
        var day = LocalDate.of(2026, 12, 17)
        val search = SearchController(test, { engine }, { now }, dispatcher) { day }.apply {
            placeChanged(SearchPlace(budgetId = "budget-a", revision = "t1", month = "2026-12", page = "budget", access = "open"), "local")
        }
        search.show("gro")
        test.advanceUntilIdle()
        assertEquals("2026-12-17", engine.lastContext!!.getJSONObject("calculation").getString("asOfDate"))
        val first = search.page!!

        day = day.plusDays(1)
        search.dayChanged()
        test.advanceUntilIdle()
        assertEquals("a refresh at midnight", 1, engine.calls.count { it == "search_refresh" })
        assertEquals("2026-12-18", engine.lastContext!!.getJSONObject("calculation").getString("asOfDate"))
        assertTrue("the page shown was asked on the 18th", search.page!!.request > first.request && search.page!!.contextKey != first.contextKey)
        search.dayChanged()
        test.advanceUntilIdle()
        assertEquals("the same day twice refreshes once", 1, engine.calls.count { it == "search_refresh" })

        // Asleep past the next midnight (no tick): typing refreshes before it asks.
        day = day.plusDays(1)
        search.type("groc")
        test.advanceUntilIdle()
        assertEquals(2, engine.calls.count { it == "search_refresh" })
        assertTrue(engine.calls.lastIndexOf("search_refresh") < engine.calls.lastIndexOf("search_query"))
        assertEquals("2026-12-19", engine.lastContext!!.getJSONObject("calculation").getString("asOfDate"))
    }
}
