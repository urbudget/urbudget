package app.urbudget.nativeapp

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.urbudget.nativeapp.search.NativeSearchService
import app.urbudget.nativeapp.search.RegisterReads
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The register on the shared matcher (Search UrBudget, Request 57, check S01), against the engine
 * itself: every case of shared/fixtures/search-register.json, the cross-client fixture the Rust
 * matcher and the desktop check too, read through Android's own path (`register_prepare`, then
 * `register_query` and the reply's bitset and line ordinals in [RegisterReads]). The register then
 * draws exactly the matched receipts on its account's side ([RegisterIndex.select]); the order and
 * the drawing are the phone's, the membership the matcher's.
 */
@RunWith(AndroidJUnit4::class)
class RegisterMatcherFixtureTest {
    private lateinit var session: EditSession

    @Before fun setup() {
        requireEmulator()
        session = EditSession()
    }
    @After fun clean() { if (::session.isInitialized) session.close() }

    private data class Hit(val id: String, val lines: List<String>)
    private data class Answer(val count: Int, val receivingRows: Int, val hits: List<Hit>, val schedules: List<Hit>)

    private fun hits(array: JSONArray) = (0 until array.length()).map { i ->
        val hit = array.getJSONObject(i)
        val lines = hit.getJSONArray("lines")
        Hit(hit.getString("id"), (0 until lines.length()).map(lines::getString))
    }

    /** A receipt's lines on [account]'s side: all of them on its own account (or All), else the legs reaching it. */
    private fun side(budget: JSONObject, list: String, id: String, account: String): List<String> {
        val rows = budget.getJSONArray(list)
        val row = (0 until rows.length()).map(rows::getJSONObject).first { it.getString("id") == id }
        val splits = row.optJSONArray("splits") ?: return listOf("$id:0")
        val all = (0 until splits.length()).toList()
        val legs = all.filter { splits.getJSONObject(it).optString("transferAccountId") == account }
        val ordinals = if (account.isEmpty() || account == row.optString("accountId") || legs.isEmpty()) all else legs
        return ordinals.map { "$id:$it" }
    }

    @Test fun everySharedCaseReadsAsTheMatcherAnswersAndIsDrawnWhole() = runBlocking {
        val fixture = InstrumentationRegistry.getInstrumentation().context.assets.open("search-register.json")
            .bufferedReader().use { JSONObject(it.readText()) }
        val budget = fixture.getJSONObject("budget")
        session.make(JSONObject(budget.toString()))
        val reads = RegisterReads(NativeSearchService { method, params -> NativeServices.call(method, params) })
        val prepared = reads.prepared("")
        val index = RegisterIndex.build(budget)
        val today = fixture.getString("today")
        val cases = fixture.getJSONArray("cases")
        val wrong = mutableListOf<String>()
        for (i in 0 until cases.length()) {
            val case = cases.getJSONObject(i)
            val name = case.getString("name")
            val account = case.getString("account")
            val matches = reads.matches(prepared.revision, case.getJSONObject("query"), account, today)
            assertNotNull("The engine has register reads", matches)
            val m = matches!!
            val expect = case.getJSONObject("expect")
            val wanted = Answer(expect.getInt("count"), expect.getInt("receivingRows"), hits(expect.getJSONArray("hits")), hits(expect.getJSONArray("schedules")))
            // The reply lists lines only for receipts that matched on some of them; any other member
            // matched on its whole side (register contract, section 3), as the fixture spells out.
            val read = Answer(m.count, m.receivingRows, m.members.map { Hit(it, m.lineKeys(it).ifEmpty { side(budget, "transactions", it, account) }) },
                m.scheduleMembers.map { id -> Hit(id, m.scheduleLines[id].orEmpty().map { "$id:$it" }.ifEmpty { side(budget, "schedules", id, account) }) })
            if (read != wanted) wrong += "$name: read $read, the fixture has $wanted"
            val drawn = index.select(m.members, account, "newest").map { it.id }.toSet()
            if (drawn != m.members) wrong += "$name: drawn $drawn, matched ${m.members}"
        }
        reads.releaseAll()
        assertEquals("${cases.length()} cases", emptyList<String>(), wrong)
    }
}
