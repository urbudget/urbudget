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
import org.junit.Assert.assertNull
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

    private fun context(id: String?, token: String, access: String = "open", language: String = "en", hide: Boolean = false,
                        month: String = "2026-12", day: String = "2026-12-17") = SearchContext(
        scene = "main", profile = "local", budget = id?.let { BudgetIdentity(it, token) }, access = access, capabilities = SearchWire.CAPABILITIES,
        handlers = SearchRoutes.HANDLERS.map { HandlerInfo(it) }, language = language, hideAmounts = hide, viewMonth = month, asOfDate = day, page = "budget",
    )
    private fun fixture(name: String): JSONObject = InstrumentationRegistry.getInstrumentation().context.assets.open(name).bufferedReader().use { JSONObject(it.readText()) }
    private fun answer(page: SearchPage) = page.best?.answer ?: page.best?.choices?.firstNotNullOfOrNull { it.answer }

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

    // S02: a transfer in two legs is one receipt. A query naming Savings reads the leg that arrives
    // there, and its row opens the register on that receipt with that leg's line alone (Reserve, the
    // 30); a word alone on All accounts reads the receipt's own side (contract section 7). The phone
    // expands the movement on Savings with the same lines.
    @Test fun aTransferIsOneReceiptAndReserveOpensOnlyItsThirtyLeg() = runBlocking {
        val (id, token) = opened(sample())
        val session = SearchSession(service)
        session.open(context(id, token))
        val wrong = mutableListOf<String>()
        fun rows(text: String) = hits(ask(session, text, SearchScope.Transactions)).filter { it.kind == "transaction" }
        val savings = rows("account:Savings")
        if (savings.map { it.destination?.text("transactionId") } != listOf("legs")) wrong += "account:Savings: ${savings.map { it.key }}, expected one legs row"
        for ((text, line, memo) in listOf(Triple("account:Savings Reserve", "legs:1", "Reserve"), Triple("account:Savings Vault", "legs:0", "Vault"))) {
            val hit = rows(text).singleOrNull()
            if (hit == null) { wrong += "$text: ${rows(text).map { it.key }}, expected one legs row"; continue }
            if (hit.fields.lines.map { it.lineKey } != listOf(line)) wrong += "$text lines: ${hit.fields.lines.map { it.lineKey }}, expected [$line]"
            if (hit.fields.matched != "memo" || hit.fields.excerpt?.contains(memo) != true) wrong += "$text: matched ${hit.fields.matched} ${hit.fields.excerpt}"
            val route = hit.destination?.let(SearchRoutes::route) as? app.urbudget.nativeapp.search.SearchRoute.Register
            val handoff = route?.handoff
            if (handoff?.focus != "legs" || handoff.lineKeys != listOf(line)) wrong += "$text opens ${handoff?.focus} ${handoff?.lineKeys}, expected legs [$line]"
        }
        if (rows("Reserve").isNotEmpty()) wrong += "Reserve alone on All accounts: ${rows("Reserve").map { it.key }}"
        val reads = RegisterReads(service)
        val prepared = reads.prepared("")
        val onSavings = reads.matches(prepared.revision, RegisterQueries.live(SavedViews.State(search = "Reserve")), "savings", "2026-12-17")
        if (onSavings?.members != setOf("legs") || onSavings.lines != mapOf("legs" to listOf(1)) || onSavings.receivingRows != 1)
            wrong += "Savings register Reserve: ${onSavings?.members} ${onSavings?.lines} ${onSavings?.receivingRows}"
        // With nothing chosen a receipt is matched whole: no lines are named, and the register draws both legs.
        val whole = reads.matches(prepared.revision, RegisterQueries.live(SavedViews.State()), "savings", "2026-12-17")
        if (whole?.members != setOf("legs") || (whole.lines["legs"] ?: listOf(0, 1)) != listOf(0, 1) || whole.receivingRows != 2)
            wrong += "Savings register: ${whole?.members} ${whole?.lines} ${whole?.receivingRows}"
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

    // S12 freshness: a transaction saved through the app's own view model is found by its new memo on
    // the next query once search has refreshed on the new revision, and no longer by its old one.
    @Test fun aSaveOnThePhoneIsFoundOnTheNextQueryAfterTheRefresh() = runBlocking {
        val (id, token) = opened(sample())
        val vm = edits.model()
        val budget = vm.state.value.budget!!
        val list = budget.getJSONArray("transactions")
        val record = (0 until list.length()).map { list.getJSONObject(it) }.first { t ->
            val splits = t.optJSONArray("splits")
            splits != null && splits.length() == 1 && !splits.getJSONObject(0).isNull("categoryId") && t.optLong("amount") < 0 &&
                (t.isNull("transferAccountId") || t.optString("transferAccountId").isEmpty())
        }
        val txId = record.getString("id")
        val session = SearchSession(service)
        session.open(context(id, token))
        assertEquals(emptySet<String>(), receipts(session, "zqxfresh"))
        edits.onMain { vm.saveTransaction(JSONObject(record.toString()).put("memo", "zqxfresh lunch")) }
        vm.settle()
        assertNull("the save went through", vm.state.value.error)
        val saved = token()
        assertTrue("a new revision", saved != token)
        session.refresh(context(id, saved))
        val found = receipts(session, "zqxfresh")
        // The same edit again, as S15 makes it on the workload: a memo with a number in it.
        edits.onMain { vm.saveTransaction(JSONObject(record.toString()).put("memo", "S15 save 11")) }
        vm.settle()
        session.refresh(context(id, token()))
        val numbered = receipts(session, "S15 save 11")
        val gone = receipts(session, "zqxfresh")
        session.close()
        assertEquals(setOf(txId), found)
        assertEquals(setOf(txId), numbered)
        assertEquals(emptySet<String>(), gone)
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

    // S07–S10 on Android: the figures, as the phone's client reads them from the engine, are the review's.
    @Test fun theReviewsFiguresAsThePhoneReadsThem() {
        val wrong = mutableListOf<String>()
        fun check(what: String, actual: Any?, expected: Any?) { if (actual != expected) wrong += "$what: $actual, expected $expected" }

        // S07: both paths to December Groceries; a term and its lesson apart.
        val (sampleId, sampleToken) = opened(sample())
        var session = SearchSession(service)
        session.open(context(sampleId, sampleToken))
        val typed = answer(ask(session, "How much did I spend on groceries in December 2026?"))
        check("S07 spent", typed?.figure("spent")?.amount, 6420L)
        check("S07 receipts", typed?.transactions, listOf("small", "mixed", "credit"))
        val row = ask(session, "groceries").best
        check("S07 row", row?.key to row?.fields?.available, "category:food" to 13580L)
        val link = row?.related?.firstOrNull { it.role == "spendingThisMonth" }?.link
        val linked = link?.let { l -> session.next("groceries", SearchScope.All, l)?.let { (n, r) -> session.query(n, r) } }?.let(::answer)
        check("S07 linked spent", linked?.figure("spent")?.amount to linked?.transactions, 6420L to listOf("small", "mixed", "credit"))
        val left = answer(ask(session, "How much is left in groceries?"))
        check("S07 left", Triple(left?.figure("available")?.amount, left?.figure("assigned")?.amount, left?.figure("activity")?.amount), Triple(13580L, 20000L, -6420L))
        val term = ask(session, "what does available mean").best
        check("S07 term", term?.key, "term:available")
        val lesson = term?.related?.firstOrNull { it.role == "lesson" }?.destination
        if (lesson == null || lesson == term.destination) wrong += "S07: the term's lesson is its own destination: ${term?.destination} / $lesson"
        session.close()

        // S08: subcategory case A4 at schema 3, October 2026.
        val subs = fixture("subcategories.json")
        val a4 = JSONObject(subs.getJSONObject("budget").toString()).put("name", "S08 A4 ${System.nanoTime()}")
            .put("transactions", subs.getJSONObject("cases").getJSONObject("A4").getJSONArray("transactions"))
        a4.put("schemaVersion", maxOf(3, a4.optInt("schemaVersion")))
        val (a4Id, a4Token) = opened(a4)
        session = SearchSession(service)
        session.open(context(a4Id, a4Token, month = "2026-10", day = "2026-10-20"))
        check("S08 food", answer(ask(session, "How much did I spend on food & drinks?"))?.figure("spent")?.amount, 5500L)
        check("S08 groceries", answer(ask(session, "How much did I spend on groceries?"))?.figure("spent")?.amount, 4000L)
        check("S08 coffee", answer(ask(session, "How much did I spend on coffee?"))?.figure("spent")?.amount, 500L)
        val parent = answer(ask(session, "How much is left in groceries?"))
        check("S08 available in parent", parent?.summary to parent?.figure("available")?.amount, "availableInParent" to 44500L)
        check("S08 card reserve", answer(ask(session, "Why is my card payment short?"))?.figure("available")?.amount, 4500L)
        val coffee = ask(session, "coffee").best
        check("S08 coffee row", Triple(coffee?.kind, coffee?.fields?.path, coffee?.fields?.available), Triple("subcategory", listOf("Everyday", "Food & Drinks", "Coffee"), 44500L))
        session.close()

        // S09 and S10 on the engine fixture, 17 December 2026.
        val (engineId, engineToken) = opened(fixture("search-engine.json").getJSONObject("budget"))
        session = SearchSession(service)
        session.open(context(engineId, engineToken))
        val due = answer(ask(session, "What's due in the next 7 days?"))
        check("S09 window", due?.period?.from to due?.period?.to, "2026-12-17" to "2026-12-24")
        if (due?.figures?.none { it.role == "bill" && it.subject?.optString("scheduleId") == "electric" } != false) wrong += "S09: electricity (the 20th) not in the window: ${due?.figures}"
        check("S09 rent", answer(ask(session, "Did I pay rent?"))?.let { it.summary to it.transactions }, "linkedEntry" to listOf("scheduled:rent:2026-12-01"))
        val insurance = ask(session, "insurance").let { p -> hits(p).firstOrNull { it.key == "schedule:insurance" } }
        check("S09 paused", insurance?.kind to insurance?.fields?.inactive, "schedule" to true)
        val car = ask(session, "When will I finish my car loan?")
        check("S09 planless", answer(car)?.let { it.summary to it.figure("balance")?.amount }, "planlessLoan" to 1_500_000L)
        if (answer(car)?.figures?.any { it.role == "regularMonthly" } != false || car.best?.related?.none { it.role == "setUpPlan" } != false) wrong += "S09: planless loan has a monthly figure or no Set up a plan"
        val owe = answer(ask(session, "What do I owe this month?"))
        check("S09 owe", Triple(owe?.figure("totalRequired")?.amount, owe?.figure("totalArrears")?.amount, owe?.figure("totalExtra")?.amount), Triple(150_000L, 0L, 0L))
        val fuel = ask(session, "How much did I spend on fuel last month?").best
        check("S10 fuel", fuel?.kind to fuel?.choices?.map { it.fields.path }, "choices" to listOf(listOf("Everyday", "Fuel"), listOf("Travel", "Fuel")))
        val pick = fuel?.choices?.firstOrNull()?.related?.firstOrNull()?.link
        check("S10 picked period", pick?.json?.optJSONObject("period")?.optString("from"), "2026-11-01")
        val picked = pick?.let { l -> session.next("How much did I spend on fuel last month?", SearchScope.All, l)?.let { (n, r) -> session.query(n, r) } }?.let(::answer)
        check("S10 picked spent", picked?.figure("spent")?.amount, 6000L)
        check("S10 VTI", ask(session, "What is VTI worth?").best?.let { it.kind to it.choices.size }, "choices" to 2)
        check("S10 two cards", ask(session, "Why is my card payment short?").best?.kind, "choices")
        val none = ask(session, "How much did I spend on xyzzy?").best
        if (none != null && (none.answer != null || none.kind == "choices")) wrong += "S10: a name no record has got ${none.kind}"
        session.close()
        assertEquals(emptyList<String>(), wrong)
    }
}
