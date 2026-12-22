package app.urbudget.nativeapp

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class UncategorizedTest {
    private val budget = JSONObject()
        .put("accounts", JSONArray()
            .put(JSONObject().put("id", "checking").put("kind", "cash"))
            .put(JSONObject().put("id", "card").put("kind", "credit"))
            .put(JSONObject().put("id", "loan").put("kind", "tracking")))
        .put("categories", JSONArray()
            .put(JSONObject().put("id", "food").put("name", "Groceries"))
            .put(JSONObject().put("id", "ynab-uncat").put("name", "Uncategorized")))
    private fun tx(account: String, amount: Long, category: String?, date: String = "2026-10-10", transfer: String? = null, unassigned: Boolean? = null) =
        JSONObject().put("id", "t").put("date", date).put("accountId", account).put("amount", amount).put("payee", "Shop")
            .put("transferAccountId", transfer ?: JSONObject.NULL)
            .put("splits", JSONArray().put(JSONObject().put("amount", amount).put("categoryId", category ?: JSONObject.NULL).apply { if (unassigned != null) put("unassigned", unassigned) }))
    private val test = Uncategorized(budget)

    // Which lines need a category is the engine's rule (ledger::needs_category), tested in Rust
    // (ledger.rs needs_category_follows_the_budget_side_and_unassigned_on_purpose, attention/tests.rs
    // against shared/fixtures/needs-category.json). The app reads the engine's set ([Uncategorized.Counts]).

    /** Unassigned is decided by the money, as ledger::classify does: what comes in with no category is income. */
    @Test fun incomeWithNoCategoryIsUnassignedMarkedOrNot() {
        // As the SMS reader, the assistant and bank imports leave it: no category and no mark.
        assertTrue(lineUnassigned(tx("checking", 500, null)))
        assertTrue(lineUnassigned(tx("checking", 500, null, unassigned = false)))
        // Money out is Unassigned's only when taken from it on purpose.
        assertTrue(lineUnassigned(tx("checking", -500, null, unassigned = true)))
        assertFalse(lineUnassigned(tx("checking", -500, null)))
        // A category, a move between budget accounts, or a tracking account's own line isn't.
        assertFalse(lineUnassigned(tx("checking", 500, "food")))
        assertFalse(lineUnassigned(tx("checking", 500, null, transfer = "card")))
        assertFalse(lineUnassigned(tx("loan", 500, null)))
        // Into the budget from tracking is income; out to it is spending that needs a category.
        assertTrue(lineUnassigned(tx("loan", -500, null, transfer = "checking")))
        assertFalse(lineUnassigned(tx("loan", 500, null, transfer = "checking")))
    }

    private fun lineUnassigned(t: JSONObject) = test.unassigned(t, t.getJSONArray("splits").getJSONObject(0))

    /**
     * The engine's one set (shared/fixtures/needs-category.json, attention.rs), read as the app reads
     * it: counts, which transactions, which of their lines, and the budget accounts they spend. The
     * first seven cases are the search review's measured ones (S04).
     */
    @Test fun theEnginesSetIsReadWithItsLines() {
        val fixture = JSONObject(java.io.File("../../shared/fixtures/needs-category.json").readText())
        val day = fixture.getString("asOfDate")
        val cases = fixture.getJSONArray("cases")
        val counts = ArrayList<Int>()
        for (i in 0 until cases.length()) {
            val case = cases.getJSONObject(i)
            val name = case.getString("name")
            val answer = case.getJSONObject("read")
            val read = Uncategorized.Counts.of(answer)
            counts += read.total
            assertEquals(name, day, read.day)
            val entries = answer.getJSONArray("transactions")
            assertEquals(name, (0 until entries.length()).map { entries.getJSONObject(it).getString("transactionId") }, read.ids)
            for (e in (0 until entries.length()).map { entries.getJSONObject(it) }) {
                val id = e.getString("transactionId")
                val lines = e.getJSONArray("lines").let { l -> (0 until l.length()).mapTo(HashSet()) { l.getJSONObject(it).getInt("ordinal") } }
                assertEquals(name, lines, read.lines[id])
                val accounts = e.getJSONArray("budgetAccountIds").let { a -> (0 until a.length()).map { a.getString(it) } }
                assertEquals(name, accounts, read.accounts[id])
            }
            assertEquals(name, read.total, read.ids.size)
        }
        assertEquals(listOf(0, 0, 1, 1, 0, 1, 0), counts.take(7))
        val several = Uncategorized.Counts.of(cases.getJSONObject(9).getJSONObject("read"))
        assertEquals(mapOf("checking" to 1, "card" to 1), several.byAccount)
        assertEquals(900L, several.amount)
    }

    @Test fun aCountOpensExactlyWhatItCounts() {
        assertEquals(app.urbudget.nativeapp.ui.RegisterTarget(category = "__none", through = "2026-12-17"),
            app.urbudget.nativeapp.ui.RegisterTarget.needsCategory("2026-12-17"))
    }
}
