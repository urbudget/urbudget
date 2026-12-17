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
    private val test = Uncategorized(budget, "2026-10-21")

    @Test fun spendingWithNoCategoryNeedsOne() {
        assertTrue(test.needs(tx("checking", -500, null)))
        assertTrue(test.needs(tx("card", -500, "ynab-uncat")))
        assertFalse(test.needs(tx("checking", -500, "food")))
    }

    @Test fun incomeTransfersTrackingAndFutureDoNot() {
        assertFalse(test.needs(tx("checking", 500, null)))
        assertFalse(test.needs(tx("checking", -500, null, unassigned = true)))
        assertFalse(test.needs(tx("checking", -500, null, transfer = "card")))
        assertFalse(test.needs(tx("loan", -500, null)))
        assertFalse(test.needs(tx("checking", -500, null, date = "2026-11-01")))
    }

    /** The store writes `unassigned` from `source` on every read, so a copy without `source` answers the same. */
    @Test fun aLightCopyAnswersAsTheWholeOneDoes() {
        fun imported(category: String) = JSONObject().put("category_name", category)
        assertFalse(test.needs(tx("checking", -500, null).put("source", imported("Inflow: Ready to Assign"))))
        assertFalse(test.needs(tx("checking", -500, null, unassigned = true).put("hasImportSource", true)))
        assertTrue(test.needs(tx("checking", -500, null).put("source", imported("Groceries"))))
        assertTrue(test.needs(tx("checking", -500, null, unassigned = false).put("hasImportSource", true)))
    }

    /**
     * Money out moved to Unassigned once cleared the category and wrote no `unassigned`, so it read
     * as needing a category. The engine now writes the mark with the choice (ledger::set_category);
     * rows saved before then still read as needing one, here as in the engine.
     */
    @Test fun anInflowRowMovedToUnassignedInBulkNeedsACategoryUntilItsLoaded() {
        val whole = tx("checking", -500, null).put("source", JSONObject().put("category_name", "Inflow: Ready to Assign"))
        assertFalse(test.needs(whole))
        assertTrue(test.needs(tx("checking", -500, null).put("hasImportSource", true)))
        assertFalse(test.needs(tx("checking", -500, null, unassigned = true).put("hasImportSource", true)))
    }

    @Test fun transfersToTrackingNeedACategoryOnTheBudgetSide() {
        assertTrue(test.needs(tx("checking", -500, null, transfer = "loan")))
        // Seen from the tracking side, money arriving there left the budget.
        assertTrue(test.needs(tx("loan", 500, null, transfer = "checking")))
    }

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
     * The engine's one set (shared/fixtures/needs-category.json, attention.rs): counts are read from
     * its answer, and the row label's rule marks exactly its transactions and lines. The first seven
     * cases are the search review's measured ones (S04).
     */
    @Test fun theRowLabelMarksExactlyTheEnginesSet() {
        val fixture = JSONObject(java.io.File("../../shared/fixtures/needs-category.json").readText())
        val day = fixture.getString("asOfDate")
        val cases = fixture.getJSONArray("cases")
        val counts = ArrayList<Int>()
        for (i in 0 until cases.length()) {
            val case = cases.getJSONObject(i)
            val name = case.getString("name")
            val b = case.getJSONObject("budget")
            val read = Uncategorized.Counts.of(case.getJSONObject("read"))
            counts += read.total
            assertEquals(name, day, read.day)
            val rule = Uncategorized(b, day)
            val transactions = b.getJSONArray("transactions")
            val all = (0 until transactions.length()).map { transactions.getJSONObject(it) }
            assertEquals(name, read.ids.sorted(), all.filter { rule.needs(it) }.map { it.getString("id") }.sorted())
            val entries = case.getJSONObject("read").getJSONArray("transactions")
            for (t in all) {
                val entry = (0 until entries.length()).map { entries.getJSONObject(it) }.firstOrNull { it.getString("transactionId") == t.getString("id") }
                val lines = entry?.getJSONArray("lines")?.let { l -> (0 until l.length()).map { l.getJSONObject(it).getInt("ordinal") } }.orEmpty()
                val splits = t.getJSONArray("splits")
                assertEquals(name, lines, (0 until splits.length()).filter { rule.needs(t, splits.getJSONObject(it)) })
            }
            // Its count by the budget account it spends is the engine's, as the account badges show it.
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
