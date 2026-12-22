package app.urbudget.nativeapp.search

import app.urbudget.nativeapp.CanonicalJson
import app.urbudget.nativeapp.RegisterQueries
import app.urbudget.nativeapp.SavedViews
import app.urbudget.nativeapp.ServiceError
import app.urbudget.nativeapp.serviceCode
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The register's reads on the shared matcher (Request 57, register contract section 3), from the
 * Android side: the query the register sends for each of the review's examples (README, "What the
 * current clients actually do"), and how it reads the replies — membership over the prepared ids,
 * matched lines per receipt, handles kept and let go.
 *
 * The engine here is a typed stand-in: it answers only the exact queries the contract gives for each
 * example, with the replies the review expects and the matcher's Rust tests give (apples is "BA==",
 * {"2":[0]}; Reserve on Savings is {"4":[1]}). It checks the client's half; the matcher's own tests
 * check the matching.
 */
class RegisterReadsTest {
    /** The sample's receipts in the index's order (search-sample.json; the matcher's Rust test). */
    private val ids = listOf("other", "small", "mixed", "credit", "legs")

    private class Reply(val count: Int, val members: List<Int>, val lines: Map<Int, List<Int>> = emptyMap(), val receivingRows: Int = 0)

    /** register_* over the sample: [table] maps "account|canonical query" to a reply; any other query is a test failure. */
    private inner class Matcher(val table: Map<String, Reply>) : SearchService {
        val calls = ArrayList<Pair<String, JSONObject>>()
        var prepared = 0
        val released = ArrayList<String>()
        var forget: String? = null
        override fun call(method: String, params: JSONObject): Any? {
            calls += method to params
            return when (method) {
                "register_prepare" -> JSONObject().put("handle", "h${++prepared}").put("revision", params.optString("expectedToken")).put("count", ids.size)
                    .put("ids", JSONArray(ids)).put("schedules", JSONArray())
                "register_query" -> {
                    val handle = params.getString("handle")
                    if (handle in released || handle == forget) throw ServiceError("REGISTER_NO_INDEX", handle)
                    val key = params.getString("account") + "|" + CanonicalJson.write(params.getJSONObject("query"))
                    val reply = table[key] ?: throw AssertionError("the register sent a query the contract doesn't give for this example: $key")
                    JSONObject().put("handle", handle).put("count", reply.count).put("receivingRows", reply.receivingRows)
                        .put("members", RegisterBits.encode(reply.members, ids.size))
                        .put("lines", JSONObject().apply { reply.lines.forEach { (i, o) -> put(i.toString(), JSONArray(o)) } })
                        .put("scheduleCount", 0).put("scheduleMembers", "").put("scheduleLines", JSONObject())
                }
                "register_release" -> { released += params.getString("handle"); JSONObject.NULL }
                else -> throw UnsupportedOperationException("Unknown native service command: $method")
            }
        }
    }

    private fun text(words: String) = """{"terms":[],"text":${JSONObject.quote(words)}}"""

    @Test fun bitsetsAreLeastSignificantFirstOverThePreparedIds() {
        assertEquals(setOf("mixed"), RegisterBits.members("BA==", ids))
        assertEquals(setOf("legs"), RegisterBits.members("EA==", ids))
        assertEquals(ids.toSet(), RegisterBits.members("Hw==", ids))
        assertEquals(emptySet<String>(), RegisterBits.members("", ids))
        assertEquals("BA==", RegisterBits.encode(listOf(2), ids.size))
        // Past the first byte.
        val many = (0 until 12).map { "t$it" }
        assertEquals(setOf("t0", "t9"), RegisterBits.members(RegisterBits.encode(listOf(0, 9), 12), many))
    }

    /** The review's ten register examples: what the register sends, and what it reads back. */
    @Test fun theReviewsTenExamples() {
        val table = mapOf(
            // 1. Groceries filter plus soap: none (soap is Household's line).
            "|" + """{"terms":[{"field":"category","id":"food","value":""}],"text":"soap"}""" to Reply(0, emptyList()),
            // 2. Market Maple: both words, any order.
            "|" + text("Market Maple") to Reply(3, listOf(0, 1, 2)),
            // 3. Elm counter: the Household split's own payee.
            "|" + text("Elm counter") to Reply(1, listOf(2), mapOf(2 to listOf(1))),
            // 4. Checking as plain text: every receipt on it.
            "|" + text("Checking") to Reply(5, listOf(0, 1, 2, 3, 4)),
            // 5. cafe for Café.
            "|" + text("cafe") to Reply(1, listOf(0)),
            // 6. بقالة for a memo with vowel marks.
            "|" + text("بقالة") to Reply(1, listOf(1)),
            // 7. 72.40: one receipt, two contributing lines.
            "|" + text("72.40") to Reply(1, listOf(2), mapOf(2 to listOf(0, 1))),
            // 8. The same in Arabic-Indic digits.
            "|" + text("٧٢٫٤٠") to Reply(1, listOf(2), mapOf(2 to listOf(0, 1))),
            // 9. apples: the grocery line only.
            "|" + text("apples") to Reply(1, listOf(2), mapOf(2 to listOf(0))),
            // 10. Savings and its two incoming legs. Opened with nothing chosen it's the whole register (no query: the
            // register's own lines, one movement of 50, RegisterDisplayTest); filtered, each leg keeps its own clearing
            // and flag: blue and uncleared is no leg (blue is cleared, red is uncleared), so no receipt...
            "savings|" + """{"terms":[{"field":"status","value":"uncleared"},{"field":"flag","value":"blue"}],"text":""}""" to Reply(0, emptyList()),
            // ...and cleared is the 20 leg alone.
            "savings|" + """{"terms":[{"field":"status","value":"cleared"}],"text":""}""" to Reply(1, listOf(4), mapOf(4 to listOf(0)), receivingRows = 1),
        )
        val reads = RegisterReads(Matcher(table))
        fun run(state: SavedViews.State) = reads.matches("t1", RegisterQueries.live(state), state.account, "2026-12-17")

        assertEquals(emptySet<String>(), run(SavedViews.State(category = "food", search = "soap")).members)
        assertEquals(setOf("other", "small", "mixed"), run(SavedViews.State(search = "Market Maple")).members)
        run(SavedViews.State(search = "Elm counter")).let { assertEquals(setOf("mixed"), it.members); assertEquals(listOf("mixed:1"), it.lineKeys("mixed")) }
        assertEquals(5, run(SavedViews.State(search = "Checking")).count)
        assertEquals(setOf("other"), run(SavedViews.State(search = "cafe")).members)
        assertEquals(setOf("small"), run(SavedViews.State(search = "بقالة")).members)
        run(SavedViews.State(search = "72.40")).let { assertEquals(1, it.count); assertEquals(listOf("mixed:0", "mixed:1"), it.lineKeys("mixed")) }
        run(SavedViews.State(search = "٧٢٫٤٠")).let { assertEquals(setOf("mixed"), it.members); assertEquals(2, it.lines["mixed"]!!.size) }
        run(SavedViews.State(search = "apples")).let {
            assertEquals(setOf("mixed"), it.members)
            assertEquals("split isolation: the grocery line only", listOf("mixed:0"), it.lineKeys("mixed"))
        }
        assertEquals("statuses and flags stay on their own legs", emptySet<String>(), run(SavedViews.State(account = "savings", status = "uncleared", flag = "blue")).members)
        run(SavedViews.State(account = "savings", status = "cleared")).let {
            assertEquals(setOf("legs"), it.members)
            assertEquals(1, it.count)
            assertEquals("the cleared leg's line only", listOf(0), it.lines["legs"])
        }
    }

    /** A Savings search for Reserve: the second incoming leg, highlighted alone (the transfer problem). */
    @Test fun reserveOnSavingsMatchesOnlyThe30Leg() {
        val reads = RegisterReads(Matcher(mapOf("savings|" + text("Reserve") to Reply(1, listOf(4), mapOf(4 to listOf(1)), receivingRows = 1))))
        val found = reads.matches("t1", RegisterQueries.live(SavedViews.State(account = "savings", search = "Reserve")), "savings", "2026-12-17")
        assertEquals(setOf("legs"), found.members)
        assertEquals(1, found.receivingRows)
        assertEquals(listOf("legs:1"), found.lineKeys("legs"))
    }

    /** A stored inclusive bound stays inclusive; `>` typed into the search stays strict. At 72.40 they differ. */
    @Test fun strictAndInclusiveBoundsAt7240() {
        val table = mapOf(
            "|" + """{"terms":[{"field":"amount","op":">=","value":7240}],"text":""}""" to Reply(1, listOf(2)),
            "|" + text(">72.40") to Reply(0, emptyList()),
        )
        val reads = RegisterReads(Matcher(table))
        // A schema 1 view's At least 72.40 (minimum, in hundredths).
        val stored = reads.matches("t1", RegisterQueries.live(SavedViews.State(minimum = 7240)), "", "2026-12-17")
        assertEquals(setOf("mixed"), stored.members)
        val typed = reads.matches("t1", RegisterQueries.live(SavedViews.State(search = ">72.40")), "", "2026-12-17")
        assertEquals(emptySet<String>(), typed.members)
    }

    @Test fun oneIndexPerRevisionAndTheOldOneGoesWhenTheNewAnswers() {
        val engine = Matcher(mapOf("|" + text("apples") to Reply(1, listOf(2), mapOf(2 to listOf(0)))))
        val reads = RegisterReads(engine)
        val query = RegisterQueries.live(SavedViews.State(search = "apples"))
        reads.matches("t1", query, "", "2026-12-17")
        reads.matches("t1", query, "", "2026-12-17")
        assertEquals("one prepare for the revision", 1, engine.prepared)
        assertEquals("t1", engine.calls.first().second.getString("expectedToken"))
        reads.matches("t2", query, "", "2026-12-17")
        assertEquals(2, engine.prepared)
        assertEquals("the previous revision goes once the new one has answered", listOf("h1"), engine.released)
        assertEquals(listOf("h2"), reads.handles)
        reads.releaseAll()
        assertEquals(listOf("h1", "h2"), engine.released)
        assertTrue(reads.handles.isEmpty())
    }

    @Test fun anUnknownHandlePreparesAgainOnce() {
        val engine = Matcher(mapOf("|" + text("apples") to Reply(1, listOf(2), mapOf(2 to listOf(0)))))
        val reads = RegisterReads(engine)
        val query = RegisterQueries.live(SavedViews.State(search = "apples"))
        reads.matches("t1", query, "", "2026-12-17")
        engine.forget = "h1"
        val again = reads.matches("t1", query, "", "2026-12-17")
        assertEquals("h2", again.handle)
        assertEquals(setOf("mixed"), again.members)
    }

    @Test fun anEngineWithoutRegisterReadsIsAnErrorNotTheRegistersOwnMatching() {
        val reads = RegisterReads { method, _ -> throw IllegalStateException("Unknown native service command: $method") }
        val failure = runCatching { reads.matches("t1", RegisterQueries.live(SavedViews.State(search = "apples")), "", "2026-12-17") }.exceptionOrNull()
        assertEquals("Unknown native service command: register_prepare", failure?.message)
    }

    @Test fun aBadQueryIsTheEnginesErrorNotAnEmptyList() {
        val reads = RegisterReads { method, _ ->
            if (method == "register_prepare") JSONObject().put("handle", "h1").put("ids", JSONArray()).put("schedules", JSONArray())
            else throw ServiceError("REGISTER_BAD_QUERY", "unknown field")
        }
        val failure = runCatching { reads.matches("t1", JSONObject().put("text", "").put("terms", JSONArray()), "", "2026-12-17") }.exceptionOrNull()
        assertEquals(RegisterReads.BAD_QUERY, failure?.serviceCode())
    }

    @Test fun theHolderKeepsOneBudgetsReadsAndLetsThemGo() {
        val engine = Matcher(mapOf("|" + text("apples") to Reply(1, listOf(2), mapOf(2 to listOf(0)))))
        SearchBackends.override = engine
        try {
            val first = RegisterReadsHolder.of("budget-a")!!
            first.matches("t1", RegisterQueries.live(SavedViews.State(search = "apples")), "", "2026-12-17")
            val second = RegisterReadsHolder.of("budget-b")!!
            assertTrue(first !== second)
            assertEquals("switching budgets lets the last one's index go", listOf("h1"), engine.released)
            assertNull(RegisterReadsHolder.of(null))
        } finally {
            RegisterReadsHolder.close()
            SearchBackends.override = null
        }
    }
}
