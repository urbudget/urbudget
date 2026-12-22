package app.urbudget.nativeapp.search

import app.urbudget.nativeapp.ServiceError
import app.urbudget.nativeapp.serviceCode
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The search session's binding (Request 57, contract section 1): a page shows only when its session,
 * request, context key and language epoch are the latest's; a refresh or a newer request makes earlier
 * replies stale. The engine here is a typed stand-in that answers in the contract's shapes.
 */
class SearchSessionTest {
    /** Answers search_* as the contract says; [reply] decides each query's page fields. */
    private class Engine : SearchService {
        val calls = ArrayList<Pair<String, JSONObject>>()
        var key = 0
        var epoch = 1
        var reply: (JSONObject) -> JSONObject = { request -> page(request) }
        var error: String? = null

        fun page(request: JSONObject, contextKey: String = "k$key", language: Int = epoch, session: String = "s1", superseded: Boolean = false) =
            JSONObject().put("contract", SearchWire.CONTRACT).put("session", session).put("request", request.getLong("request"))
                .put("contextKey", contextKey).put("languageEpoch", language).put("superseded", superseded)
                .put("interpretation", JSONObject().put("catalogVersion", 1)).put("groups", JSONArray())
                .put("sources", JSONArray().put(JSONObject().put("source", "budget").put("state", "complete")))

        override fun call(method: String, params: JSONObject): Any? {
            calls += method to params
            error?.let { throw ServiceError(it.substringBefore(": "), it.substringAfter(": ")) }
            return when (method) {
                "search_open", "search_refresh" -> JSONObject().put("session", "s1").put("contextKey", "k${++key}").put("languageEpoch", epoch).put("budget", "complete")
                "search_query" -> reply(params.getJSONObject("request"))
                "search_resolve" -> JSONObject().put("valid", true).put("destination", params.getJSONObject("destination"))
                "search_sources" -> JSONObject().put("contextKey", "k$key")
                "search_close" -> JSONObject.NULL
                else -> throw UnsupportedOperationException("Unknown native service command: $method")
            }
        }
    }

    private val ctx = SearchContext(scene = "main", profile = "local", budget = BudgetIdentity("budget-a", "t1"), access = "open",
        capabilities = SearchWire.CAPABILITIES, handlers = listOf(HandlerInfo("settings.privacy", "Privacy")), language = "en", hideAmounts = true,
        viewMonth = "2026-12", asOfDate = "2026-12-17", page = "budget")

    @Test fun theLatestRequestsPageShows() {
        val engine = Engine()
        val session = SearchSession(engine).apply { open(ctx) }
        val (number, request) = session.next("maple", SearchScope.All)!!
        val page = session.query(number, request)
        assertNotNull(page)
        assertEquals(number, page!!.request)
        assertEquals("maple", request.getString("text"))
        assertEquals("all", request.getString("scope"))
    }

    @Test fun anEarlierRequestsPageIsDropped() {
        val engine = Engine()
        val session = SearchSession(engine).apply { open(ctx) }
        val (first, firstRequest) = session.next("ma", SearchScope.All)!!
        val (second, secondRequest) = session.next("map", SearchScope.All)!!
        assertNull("a reply to an earlier request never shows", session.query(first, firstRequest))
        assertNotNull(session.query(second, secondRequest))
        assertTrue(second > first)
    }

    @Test fun aPageFromAnotherContextLanguageOrSessionIsDropped() {
        val engine = Engine()
        val session = SearchSession(engine).apply { open(ctx) }
        engine.reply = { engine.page(it, contextKey = "old") }
        session.next("a", SearchScope.All)!!.let { (n, r) -> assertNull("another context key", session.query(n, r)) }
        engine.reply = { engine.page(it, language = 7) }
        session.next("a", SearchScope.All)!!.let { (n, r) -> assertNull("another language epoch", session.query(n, r)) }
        engine.reply = { engine.page(it, session = "s0") }
        session.next("a", SearchScope.All)!!.let { (n, r) -> assertNull("another session", session.query(n, r)) }
        engine.reply = { engine.page(it, superseded = true) }
        session.next("a", SearchScope.All)!!.let { (n, r) -> assertNull("superseded", session.query(n, r)) }
        engine.reply = { engine.page(it).put("contract", 1) }
        session.next("a", SearchScope.All)!!.let { (n, r) -> assertNull("another contract", session.query(n, r)) }
    }

    @Test fun aRefreshMakesEveryEarlierReplyStale() {
        val engine = Engine()
        val session = SearchSession(engine).apply { open(ctx) }
        val (number, request) = session.next("maple", SearchScope.All)!!
        // The reply is computed under the old key, then an edit refreshes the session before it lands.
        val late = engine.page(request)
        session.refresh(ctx.copy(budget = BudgetIdentity("budget-a", "t2")))
        assertFalse(session.accepts(SearchReplies.page(late)))
        assertEquals("search_refresh", engine.calls.last().first)
        assertEquals("t2", engine.calls.last().second.getJSONObject("context").getJSONObject("budget").getString("token"))
        // A new request after the refresh shows.
        val (after, afterRequest) = session.next("maple", SearchScope.All)!!
        assertTrue(after > number)
        assertNotNull(session.query(after, afterRequest))
    }

    @Test fun aLanguageChangeRefusesRepliesEvenAfterSwitchingBack() {
        val engine = Engine()
        val session = SearchSession(engine).apply { open(ctx) }
        val (_, request) = session.next("maple", SearchScope.All)!!
        val english = engine.page(request)
        engine.epoch = 2
        session.refresh(ctx.copy(language = "ar"))
        engine.epoch = 3
        session.refresh(ctx.copy(language = "en"))
        assertFalse(session.accepts(SearchReplies.page(english)))
    }

    @Test fun aStaleRequestErrorIsDroppedNotShown() {
        val engine = Engine()
        val session = SearchSession(engine).apply { open(ctx) }
        val (number, request) = session.next("maple", SearchScope.All)!!
        engine.error = "SEARCH_STALE_REQUEST: a newer request"
        assertNull(session.query(number, request))
        engine.error = "SEARCH_STALE_CONTEXT: another budget"
        val failure = runCatching { session.query(number, request) }.exceptionOrNull()
        assertTrue("a stale context goes back to the caller, to refresh", failure?.serviceCode() == SearchWire.STALE_CONTEXT)
    }

    @Test fun theContextCarriesPrivacyAndHandlersAndNeverTheQuery() {
        val engine = Engine()
        val session = SearchSession(engine)
        session.open(ctx, listOf(SavedViewSource("v1", "Market runs", "", false)))
        val params = engine.calls.single().second
        assertEquals(SearchWire.CONTRACT, params.getInt("contract"))
        val sent = params.getJSONObject("context")
        assertTrue(sent.getJSONObject("privacy").getBoolean("hideAmounts"))
        assertEquals("android", sent.getString("platform"))
        assertEquals("Privacy", sent.getJSONArray("handlers").getJSONObject(0).getString("title"))
        assertEquals("2026-12-17", sent.getJSONObject("calculation").getString("asOfDate"))
        assertEquals("Market runs", params.getJSONObject("sources").getJSONArray("savedViews").getJSONObject(0).getString("name"))
        session.next("my secret words", SearchScope.Transactions)
        assertFalse("the query is in the request, not the context", sent.toString().contains("secret"))
    }

    @Test fun clientAttentionCarriesOnlyItsOwnGroupsInRustsShape() {
        val engine = Engine()
        val session = SearchSession(engine).apply { open(ctx) }
        val mine = ClientAttention("local", "budget-a", "t1", "2026-12-17T09:00:00Z",
            listOf(ClientAttention.Group("bankMessages", "complete", 3, "bankMessages.pending", "bankMessages")))
        session.sources(emptyList(), mine)
        val sent = engine.calls.last().second.getJSONObject("sources").getJSONObject("attention")
        val group = sent.getJSONArray("groups").getJSONObject(0)
        // Rust's ClientAttentionGroup denies unknown fields: exactly these.
        assertEquals(setOf("kind", "availability", "count", "destination", "handle"), group.keys().asSequence().toSet())
        assertEquals("bankMessages.pending", group.getString("destination"))
        assertEquals(setOf("profileId", "budgetId", "sourceRevision", "asOf", "groups"), sent.keys().asSequence().toSet())
    }

    @Test fun closeReleasesTheSessionOnce() {
        val engine = Engine()
        val session = SearchSession(engine).apply { open(ctx) }
        session.close()
        session.close()
        assertEquals(1, engine.calls.count { it.first == "search_close" })
        assertNull(session.next("a", SearchScope.All))
    }

    @Test fun resolveOpensOnlyWhatIsStillValid() {
        val engine = Engine()
        val session = SearchSession(engine).apply { open(ctx) }
        val destination = SearchDestination("budget.category", JSONObject().put("categoryId", "food"))
        assertTrue(session.resolve(destination).valid)
        val closed = SearchSession(engine)
        assertFalse("no session: stale", closed.resolve(destination).valid)
    }

    @Test fun aPageReadsAnswersFiguresAndStates() {
        val json = JSONObject("""{"contract":2,"session":"s1","request":4,"contextKey":"k1","languageEpoch":1,
            "interpretation":{"intent":"spentIn","period":{"from":"2026-12-01","to":"2026-12-17","rule":"thisMonth","wholeMonths":false},"catalogVersion":1},
            "best":{"key":"category:food","kind":"category","reason":"intent","title":"Groceries","fields":{"categoryId":"food","path":["Everyday","Groceries"]},
              "answer":{"intent":"spentIn","summary":"spentAcross","asOf":"2026-12-17","figures":[{"role":"spent","amount":6420},{"role":"count","count":3}],"transactions":["small","mixed","credit"]},
              "destination":{"key":"transactions.query","args":{"transactionIds":["small","mixed","credit"]}}},
            "groups":[{"kind":"transactions","hits":[],"more":false,"state":"partial"}],
            "sources":[{"source":"budget","state":"partial"},{"source":"app","state":"complete"}]}""")
        val page = SearchReplies.page(json)
        assertEquals("2026-12-01" to "2026-12-17", page.interpretation.period!!.from to page.interpretation.period!!.to)
        assertEquals(6420L, page.best!!.answer!!.figure("spent")!!.amount)
        assertEquals(3, page.best!!.answer!!.figure("count")!!.count)
        assertEquals(listOf("small", "mixed", "credit"), page.best!!.destination!!.transactionIds)
        assertEquals(SourceState.Partial, page.source("budget"))
        assertFalse("never an all-clear from a partial source", page.allComplete)
    }

    @Test fun backgroundExpiresAfterAMinute() {
        var now = 0L
        val background = SearchBackground { now }
        background.leave()
        assertTrue(background.covered)
        now = 59_000
        assertFalse("back within a minute: refresh, then uncover", background.back())
        assertTrue("still covered until refreshed", background.covered)
        background.uncover()
        assertFalse(background.covered)
        background.leave()
        now += 60_001
        assertTrue("more than a minute away: expired", background.back())
    }

    @Test fun backHidesTheKeyboardFirstThenRelatedThenTheGroupThenCloses() {
        assertEquals(SearchBack.Step.HideKeyboard, SearchBack.step(keyboard = true, relatedOpen = true, groupOpen = true))
        assertEquals(SearchBack.Step.CollapseRelated, SearchBack.step(keyboard = false, relatedOpen = true, groupOpen = true))
        assertEquals(SearchBack.Step.CollapseGroup, SearchBack.step(keyboard = false, relatedOpen = false, groupOpen = true))
        assertEquals(SearchBack.Step.Close, SearchBack.step(keyboard = false, relatedOpen = false, groupOpen = false))
    }
}
