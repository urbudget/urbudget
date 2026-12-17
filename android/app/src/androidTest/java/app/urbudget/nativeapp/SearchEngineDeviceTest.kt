package app.urbudget.nativeapp

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.urbudget.nativeapp.search.BudgetIdentity
import app.urbudget.nativeapp.search.ClientAttention
import app.urbudget.nativeapp.search.HandlerInfo
import app.urbudget.nativeapp.search.NativeSearchService
import app.urbudget.nativeapp.search.SearchContext
import app.urbudget.nativeapp.search.SearchDestination
import app.urbudget.nativeapp.search.SearchHit
import app.urbudget.nativeapp.search.SearchPage
import app.urbudget.nativeapp.search.SearchRoute
import app.urbudget.nativeapp.search.SearchRoutes
import app.urbudget.nativeapp.search.SearchScope
import app.urbudget.nativeapp.search.SearchSession
import app.urbudget.nativeapp.search.SearchWire
import app.urbudget.nativeapp.search.SourceState
import app.urbudget.nativeapp.ui.AnswerRoles
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Search UrBudget (Request 57) on Android against the engine itself, not the debug stand-in: the
 * phone's own session client ([SearchSession]), context, routes and answer wording, through the
 * shared service's `search_*` commands, on the engine's fixture budget (shared/fixtures/search-engine.json)
 * and the review's sample (search-register.json's budget), as of 17 December 2026.
 */
@RunWith(AndroidJUnit4::class)
class SearchEngineDeviceTest {
    private lateinit var edits: EditSession
    private val service = NativeSearchService { method, params -> NativeServices.call(method, params) }

    @Before fun setup() {
        requireEmulator()
        edits = EditSession()
    }
    @After fun clean() { if (::edits.isInitialized) edits.close() }

    private fun fixture(name: String) = InstrumentationRegistry.getInstrumentation().context.assets.open(name).bufferedReader().use { JSONObject(it.readText()) }

    /** Makes and opens [budget]; its library id and saved token. */
    private fun opened(budget: JSONObject): Pair<String, String> {
        val id = edits.make(JSONObject(budget.toString()))
        return id to (NativeServices.call("native_budget_status") as JSONObject).getString("token")
    }

    private fun context(id: String, token: String, hide: Boolean = false, language: String = "en", month: String = "2026-12", access: String = "open") = SearchContext(
        scene = "main", profile = "local", budget = BudgetIdentity(id, token), access = access, capabilities = SearchWire.CAPABILITIES,
        handlers = SearchRoutes.HANDLERS.map { HandlerInfo(it) }, language = language, hideAmounts = hide, viewMonth = month, asOfDate = "2026-12-17", page = "budget",
    )

    /** One request, asked again while the budget's index is still being built (as the screen does). */
    private fun ask(session: SearchSession, text: String, scope: SearchScope = SearchScope.All): SearchPage {
        repeat(80) {
            val (number, request) = session.next(text, scope)!!
            val page = session.query(number, request)
            assertNotNull("$text: the latest request's page is shown", page)
            if (page!!.source("budget") != SourceState.Loading) return page
            Thread.sleep(250)
        }
        fail("$text: the budget's index never finished"); throw IllegalStateException()
    }

    private fun hits(page: SearchPage): List<SearchHit> = listOfNotNull(page.best) + page.groups.flatMap { it.hits }

    private fun destinations(hit: SearchHit): List<SearchDestination> =
        listOfNotNull(hit.destination) + hit.related.mapNotNull { it.destination } + hit.choices.flatMap(::destinations)

    // S11: what the engine offers Android, Android opens.
    @Test fun everyDestinationTheEngineReturnsHasAnAndroidHandlerAndRoute() {
        val (id, token) = opened(fixture("search-engine.json").getJSONObject("budget"))
        val session = SearchSession(service)
        session.open(context(id, token))
        val registry = NativeServices.call("search_registry", JSONObject().put("platform", "android")) as JSONObject
        val destinations = registry.getJSONArray("destinations")
        val android = (0 until destinations.length()).map(destinations::getJSONObject)
            .filter { d -> (0 until d.getJSONArray("platforms").length()).any { d.getJSONArray("platforms").getString(it) == "android" } }.map { it.getString("id") }.toSet()
        assertEquals("the engine's Android keys are the phone's handlers", android, SearchRoutes.HANDLERS.toSet())
        val wrong = mutableListOf<String>()
        var seen = 0
        for (text in listOf("groceries", "maple", "visa", "mortgage", "vti", "rent", "reports", "how do i split a transaction", "What needs attention?",
            "Which bills are short?", "When will I finish my mortgage?", "What do I owe this month?", "What would Maple Market get today and why?",
            "Where did that refund go?", "How does groceries add up?", "How much is in checking?", "What is AAPL worth?", "Extra payment on my mortgage", "settings", "bank messages")) {
            val page = ask(session, text)
            for (hit in hits(page)) for (d in destinations(hit)) {
                seen++
                if (d.key !in SearchRoutes.HANDLERS) wrong += "$text: ${d.key} has no Android handler"
                else if (SearchRoutes.route(d) == null) wrong += "$text: ${d.key} ${d.args} opens nothing"
            }
        }
        session.close()
        assertTrue("some destinations were read", seen > 20)
        assertEquals(emptyList<String>(), wrong)
    }

    // S07–S10 on Android: every answer the engine gives is one the phone words, with the figures it reads.
    @Test fun everyAnswerIsOneThePhoneWordsWithTheFiguresItReads() {
        val (id, token) = opened(fixture("search-engine.json").getJSONObject("budget"))
        val session = SearchSession(service)
        session.open(context(id, token))
        val wrong = mutableListOf<String>()
        val summaries = mutableSetOf<String>()
        for (text in listOf("How much did I spend on groceries in December 2026?", "How much is left in groceries?", "How does groceries add up?",
            "How much is in checking?", "What would Maple Market get today and why?", "Where did that refund go?", "Why is my card payment short?",
            "What's due in the next 7 days?", "Which bills are short?", "Did I pay rent?", "When will I finish my car loan?", "When will I finish my mortgage?",
            "What do I owe this month?", "Extra payment on my mortgage", "What is AAPL worth?", "What needs attention?", "How much did I spend on fuel last month?")) {
            val page = ask(session, text)
            val best = page.best
            if (best == null) { wrong += "$text: no best match"; continue }
            val answers = listOfNotNull(best.answer) + best.choices.mapNotNull { it.answer }
            if (answers.isEmpty() && best.choices.isEmpty()) wrong += "$text: best is ${best.kind}, no answer or choices"
            for (a in answers) {
                summaries += a.summary
                val roles = AnswerRoles[a.summary]
                if (roles == null) wrong += "$text: sentence ${a.summary} isn't worded on Android"
                else roles.filter { a.figure(it) == null }.takeIf { it.isNotEmpty() }?.let { wrong += "$text: ${a.summary} lacks $it (has ${a.figures.map { f -> f.role }})" }
            }
            // A choice asks the question about the one chosen: its link.
            for (c in best.choices) if (c.related.none { it.role == "answer" && it.link != null }) wrong += "$text: choice ${c.key} has no answer link"
        }
        session.close()
        assertTrue("answers were read: $summaries", summaries.size >= 8)
        assertEquals(emptyList<String>(), wrong)
    }

    // S14: hidden amounts reach the engine; another budget's identity reads nothing.
    @Test fun hiddenAmountsHideMemoExcerptsAndAnotherBudgetReadsNothing() {
        val (id, token) = opened(fixture("search-register.json").getJSONObject("budget"))
        val hidden = SearchSession(service)
        hidden.open(context(id, token, hide = true))
        val masked = hits(ask(hidden, "apples")).first { it.kind == "transaction" }
        assertEquals("memo", masked.fields.matched)
        assertNull("no memo text while amounts are hidden", masked.fields.excerpt)
        hidden.close()
        val shown = SearchSession(service)
        shown.open(context(id, token))
        assertEquals("apples", hits(ask(shown, "apples")).first { it.kind == "transaction" }.fields.excerpt)
        shown.close()
        val other = SearchSession(service)
        assertEquals(SourceState.Unavailable, other.open(context("someone-else", token)).budget)
        val page = ask(other, "apples")
        assertTrue("no private rows: ${hits(page).map { it.kind }}", hits(page).none { it.kind == "transaction" })
        other.close()
    }

    // S12 and S13: a refresh or a language change makes earlier replies stale; close ends the session.
    @Test fun refreshLanguageAndCloseLeaveNothingStale() {
        val (id, token) = opened(fixture("search-engine.json").getJSONObject("budget"))
        val session = SearchSession(service)
        val first = session.open(context(id, token))
        ask(session, "groceries")
        val (number, request) = session.next("maple", SearchScope.All)!!
        val next = session.refresh(context(id, token, month = "2026-11"))
        assertNotEquals("a new month is a new context", first.contextKey, next.contextKey)
        val late = runCatching { session.query(number, request) }
        assertTrue("the earlier request is dropped or refused: $late",
            late.getOrNull() == null && (late.isSuccess || late.exceptionOrNull()?.message.orEmpty().startsWith("SEARCH_STALE")))
        val arabic = session.refresh(context(id, token, language = "ar"))
        assertNotEquals("another language is another epoch", next.languageEpoch, arabic.languageEpoch)
        val page = ask(session, "groceries")
        assertEquals(arabic.languageEpoch, page.languageEpoch)
        val opened = session.opened!!.session
        session.close()
        val after = runCatching { service.call("search_query", JSONObject().put("context", context(id, token, language = "ar").json()).put("request", JSONObject().put("session", opened).put("request", 99).put("text", "groceries"))) }
        assertTrue("closed: ${after.exceptionOrNull()?.message}", after.exceptionOrNull()?.message.orEmpty().startsWith(SearchWire.NO_SESSION))
    }

    // S04 and S11: Android's own attention group (bank messages) is counted by its inbox, shown by the engine, and opened by its key.
    @Test fun bankMessagesWaitingAreTheEnginesAttentionGroupAndOpenTheirPage() {
        val (id, token) = opened(fixture("search-engine.json").getJSONObject("budget"))
        val session = SearchSession(service)
        session.open(context(id, token))
        session.sources(emptyList(), ClientAttention("local", id, token, "2026-12-17T09:00:00Z",
            listOf(ClientAttention.Group("bankMessages", "complete", 2, "bankMessages.pending", "bankMessages"))))
        val answer = ask(session, "What needs attention?").best
        assertNotNull(answer?.answer)
        assertEquals(2, answer!!.answer!!.figure("bankMessages")?.count)
        val open = answer.related.firstOrNull { it.role == "bankMessages" }?.destination
        assertEquals("bankMessages.pending", open?.key)
        assertEquals(SearchRoute.Page(SearchRoutes.MESSAGES), SearchRoutes.route(open!!))
        assertTrue("valid when chosen", session.resolve(open).valid)
        session.close()
    }
}
