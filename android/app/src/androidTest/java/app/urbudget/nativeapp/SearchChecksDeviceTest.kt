package app.urbudget.nativeapp

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.urbudget.nativeapp.search.BudgetIdentity
import app.urbudget.nativeapp.search.HandlerInfo
import app.urbudget.nativeapp.search.NativeSearchService
import app.urbudget.nativeapp.search.RegisterReads
import app.urbudget.nativeapp.search.SearchContext
import app.urbudget.nativeapp.search.SearchHit
import app.urbudget.nativeapp.search.SearchPage
import app.urbudget.nativeapp.search.SearchRoutes
import app.urbudget.nativeapp.search.SearchScope
import app.urbudget.nativeapp.search.SearchSession
import app.urbudget.nativeapp.search.SearchWire
import app.urbudget.nativeapp.search.SourceState
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/**
 * Search UrBudget's release checks on Android (Request 57) that the earlier device tests left out,
 * through the phone's own session client and register reads against the engine on the device:
 * S12 (a budget switched for one with the same record ids, mid-query), S13 (scripts, digits and
 * whole-unit currencies as typed on a phone; two quick language switches) and S14 (practice, no
 * budget and update-required access; no write, no query text in the app's log).
 */
@RunWith(AndroidJUnit4::class)
class SearchChecksDeviceTest {
    private lateinit var edits: EditSession
    private val service = NativeSearchService { method, params -> NativeServices.call(method, params) }

    @Before fun setup() {
        requireEmulator()
        edits = EditSession()
    }
    @After fun clean() { if (::edits.isInitialized) edits.close() }

    private fun sample(): JSONObject = InstrumentationRegistry.getInstrumentation().context.assets.open("search-register.json").bufferedReader()
        .use { JSONObject(it.readText()) }.getJSONObject("budget")

    private fun opened(budget: JSONObject): Pair<String, String> {
        val id = edits.make(JSONObject(budget.toString()))
        return id to token()
    }
    private fun token() = (NativeServices.call("native_budget_status") as JSONObject).getString("token")

    private fun context(id: String?, token: String, access: String = "open", language: String = "en", hide: Boolean = false) = SearchContext(
        scene = "main", profile = "local", budget = id?.let { BudgetIdentity(it, token) }, access = access, capabilities = SearchWire.CAPABILITIES,
        handlers = SearchRoutes.HANDLERS.map { HandlerInfo(it) }, language = language, hideAmounts = hide, viewMonth = "2026-12", asOfDate = "2026-12-17", page = "budget",
    )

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
    /** The receipts a page lists (Transactions scope: every one, not the first three). */
    private fun receipts(session: SearchSession, text: String): Set<String> =
        hits(ask(session, text, SearchScope.Transactions)).filter { it.kind == "transaction" }.mapNotNull { it.destination?.text("transactionId") }.toSet()
    private fun payees(session: SearchSession, text: String): Set<String> = hits(ask(session, text)).filter { it.kind == "payee" }.map { it.title }.toSet()

    // S13: what a phone keyboard types (Arabic with and without vowel marks, Arabic-Indic and
    // full-width digits, an accent left off) finds the review's receipts, in global search and in the
    // register's own search (the same matcher, through RegisterReads).
    @Test fun scriptsAndDigitsTypedOnAPhoneFindTheSameReceiptsInSearchAndTheRegister() = runBlocking {
        val (id, token) = opened(sample())
        val session = SearchSession(service)
        session.open(context(id, token))
        val reads = RegisterReads(service)
        val prepared = reads.prepared("")
        val cases = linkedMapOf(
            "بقالة" to setOf("small"), "٧٢٫٤٠" to setOf("mixed"), "７２．４０" to setOf("mixed"), "72.40" to setOf("mixed"),
            "cafe" to setOf("other"), "Market Maple" to setOf("small", "mixed", "other"), "apples" to setOf("mixed"),
        )
        val wrong = mutableListOf<String>()
        for ((text, expected) in cases) {
            val found = receipts(session, text)
            if (found != expected) wrong += "search “$text”: $found, expected $expected"
            val register = reads.matches(prepared.revision, RegisterQueries.live(SavedViews.State(search = text)), "", "2026-12-17")
            if (register?.members?.toSet() != expected) wrong += "register “$text”: ${register?.members}, expected $expected"
        }
        session.close(); reads.releaseAll()
        assertEquals(emptyList<String>(), wrong)
    }

    // S13: Turkish dotted capitals, German ß, Arabic words that begin like the article, Japanese and a
    // whole-unit currency with dot grouping (VND: “25.000” is 25,000 dong, stored as 2,500,000).
    @Test fun turkishGermanArabicJapaneseAndVndOnAndroid() {
        val budget = JSONObject().put("schemaVersion", 1).put("name", "S13 scripts ${System.nanoTime()}").put("currency", "VND")
            .put("numberFormat", JSONObject().put("decimal", ",").put("group", "."))
            .put("accounts", JSONArray().put(JSONObject().put("id", "cash").put("name", "Tiền mặt").put("kind", "cash").put("openingBalance", 0).put("archived", false)))
            .put("categories", JSONArray().put(JSONObject().put("id", "food").put("name", "Ăn uống").put("group", "Hằng ngày").put("target", 0)))
            .put("assignments", JSONArray())
        fun tx(id: String, payee: String, amount: Long, memo: String = "") = JSONObject().put("id", id).put("date", "2026-12-10").put("accountId", "cash")
            .put("payee", payee).put("memo", memo).put("amount", amount).put("status", "cleared").put("splits", JSONArray().put(JSONObject().put("categoryId", "food").put("amount", amount)))
        budget.put("transactions", JSONArray()
            .put(tx("kebap", "İstanbul Kebap", -2_500_000))
            .put(tx("bakery", "Straße Bäckerei", -1_000_000))
            .put(tx("colors", "ألوان", -500_000))
            .put(tx("van", "وان", -300_000))
            .put(tx("cafe", "カフェ 東京", -700_000, "ランチ")))
        val (id, token) = opened(budget)
        val session = SearchSession(service)
        session.open(context(id, token))
        val cases = linkedMapOf(
            "istanbul" to setOf("kebap"), "İSTANBUL" to setOf("kebap"), "strasse" to setOf("bakery"), "straße" to setOf("bakery"),
            "ألوان" to setOf("colors"), "カフェ" to setOf("cafe"), "東京" to setOf("cafe"), "ランチ" to setOf("cafe"), "25.000" to setOf("kebap"),
        )
        val wrong = mutableListOf<String>()
        for ((text, expected) in cases) {
            val found = receipts(session, text)
            if (found != expected) wrong += "“$text”: $found, expected $expected"
        }
        session.close()
        assertEquals(emptyList<String>(), wrong)
    }

    // S13: two language switches in quick succession (English → Arabic → English): a reply to a request
    // made before either is never shown, even though the language is English again.
    @Test fun twoQuickLanguageSwitchesRefuseEveryEarlierReply() {
        val (id, token) = opened(sample())
        val session = SearchSession(service)
        val first = session.open(context(id, token))
        ask(session, "groceries")
        val (number, request) = session.next("maple", SearchScope.All)!!
        val arabic = session.refresh(context(id, token, language = "ar"))
        val english = session.refresh(context(id, token, language = "en"))
        assertNotEquals(first.languageEpoch, arabic.languageEpoch)
        assertNotEquals(arabic.languageEpoch, english.languageEpoch)
        val late = runCatching { session.query(number, request) }
        assertTrue("the reply from before both switches is dropped or refused: $late",
            late.getOrNull() == null && (late.isSuccess || late.exceptionOrNull()?.message.orEmpty().startsWith("SEARCH_STALE")))
        assertEquals(english.languageEpoch, ask(session, "maple").languageEpoch)
        session.close()
    }

    // S12: another budget opened mid-query, made from the same file (every record id the same, one
    // payee renamed): the earlier request's reply never shows, and the new budget reads its own names.
    @Test fun aBudgetWithTheSameIdsOpenedMidQueryNeverShowsTheOther() {
        val a = sample().put("name", "S12 A ${System.nanoTime()}")
        val b = sample().put("name", "S12 B ${System.nanoTime()}")
        val bTransactions = b.getJSONArray("transactions")
        for (i in 0 until bTransactions.length()) bTransactions.getJSONObject(i).let { if (it.getString("id") == "mixed") it.put("payee", "Juniper Grocer") }
        val (idA, tokenA) = opened(a)
        val session = SearchSession(service)
        session.open(context(idA, tokenA))
        assertEquals(setOf("small", "mixed", "other"), receipts(session, "maple"))
        val (number, request) = session.next("maple", SearchScope.Transactions)!!
        val (idB, tokenB) = opened(b)
        assertNotEquals(idA, idB)
        session.refresh(context(idB, tokenB))
        val late = runCatching { session.query(number, request) }
        assertTrue("A's request is dropped or refused once B is open: $late",
            late.getOrNull() == null && (late.isSuccess || late.exceptionOrNull()?.message.orEmpty().startsWith("SEARCH_STALE")))
        assertEquals("B's own names", setOf("small", "other"), receipts(session, "maple"))
        assertEquals(setOf("mixed"), receipts(session, "juniper"))
        session.close()
    }

    // S14: practice reads the practice budget; with no budget, or one a newer UrBudget made, search has
    // no private rows, answers or calculations, and the app's own places and Learn still answer.
    @Test fun practiceNoBudgetAndUpdateRequiredAccess() {
        val (id, token) = opened(sample())
        val practice = SearchSession(service)
        practice.open(context(id, token, access = "practice"))
        assertEquals(setOf("mixed"), receipts(practice, "apples"))
        practice.close()
        for ((access, budgetId) in listOf("noBudget" to null, "updateRequired" to id)) {
            val session = SearchSession(service)
            session.open(context(budgetId, token, access = access))
            for (text in listOf("apples", "Maple", "groceries", "How much did I spend on groceries in December 2026?", "What needs attention?")) {
                val page = ask(session, text)
                val private = hits(page).filter { it.kind in setOf("transaction", "moneyMove", "payee", "savedView", "category", "subcategory", "group", "account", "loan", "schedule", "holding", "attentionGroup", "choices") || it.answer != null }
                assertTrue("$access “$text”: no private rows or answers: ${private.map { "${it.kind}:${it.title}" }}", private.isEmpty())
            }
            assertTrue("$access: Learn still answers", hits(ask(session, "split transaction")).any { it.kind.startsWith("learn") || it.kind == "lesson" || it.kind == "term" })
            assertTrue("$access: the app's places still answer", hits(ask(session, "change language")).isNotEmpty())
            session.close()
        }
    }

    // S14: searching, asking and opening never write the budget or upgrade it, and the query's words
    // never reach the app's log.
    @Test fun searchingWritesNothingAndLogsNoQueryText() {
        val (id, token) = opened(sample())
        val file = File(edits.context.filesDir, "native/v2/budgets/$id/budget.sqlite3")
        val modified = file.takeIf { it.exists() }?.lastModified()
        Runtime.getRuntime().exec(arrayOf("logcat", "-c")).waitFor()
        val session = SearchSession(service)
        session.open(context(id, token))
        val secret = "zqxjprivate77"
        for (text in listOf(secret, "Maple $secret", "How much did I spend on $secret?", "apples", "What needs attention?", "72.40")) ask(session, text)
        val best = ask(session, "maple").best!!
        best.destination?.let { assertTrue(session.resolve(it).valid) }
        session.close()
        assertEquals("the saved token is unchanged", token, token())
        if (modified != null) assertEquals("the budget file is untouched", modified, file.lastModified())
        val log = Runtime.getRuntime().exec(arrayOf("logcat", "-d", "--pid=${android.os.Process.myPid()}")).inputStream.bufferedReader().readText()
        assertTrue("the query's words are not in the app's log", !log.contains(secret))
    }
}
