package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.FilingEditor
import app.urbudget.nativeapp.ui.FilingPreference
import app.urbudget.nativeapp.ui.bankAccountNamed
import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class BankCategoryTest {
    private fun suggestion(automatic: Boolean, child: String? = null) = JSONObject().put("categoryId", "past").put("subcategoryId", child ?: JSONObject.NULL)
        .put("automatic", automatic).put("matches", 3).put("total", 5)

    @Test fun samePayeeNeverOverridesARuleEarlierChoiceOrSkippedRow() {
        val rows = List(5) { i ->
            val source = JSONObject().put("payee", "Shop").put("filing", JSONObject().put("group", "Shop"))
            if (i == 1) source.put("categoryId", "rule")
            BankReviewRow(source, emptyList(), "new", "m$i", emptySet())
        }
        val editor = FilingEditor(rows, null, FilingPreference("smart") {})
        editor.picks[0] = Filing.pick("manual")
        editor.picks[2] = Filing.pick("")
        assertEquals(listOf(4), editor.remaining("Shop", mapOf(3 to "skip")))
        assertEquals(Filing.Origin.Rule, editor.at(1).origin)
        assertEquals(Filing.Origin.None, editor.at(2).origin)
    }

    /** PayPal is every shop paid through it, so its rows are never offered as one payee (`filing.group` is null). */
    @Test fun processorsAndRowsWithoutAGroupAreNeverChosenTogether() {
        val rows = List(2) { i ->
            val filing = if (i == 0) JSONObject() else JSONObject().put("group", JSONObject.NULL)
            BankReviewRow(JSONObject().put("payee", "PayPal").put("filing", filing), emptyList(), "new", "m$i", emptySet())
        }
        assertTrue(FilingEditor(rows, null, FilingPreference("smart") {}).remaining("PayPal", emptyMap()).isEmpty())
    }

    @Test fun aBankAccountIsSuggestedOnlyWhenOneUnlinkedAccountHasItsName() {
        val budget = JSONObject("""{"accounts":[{"id":"a","name":"Everyday account"},{"id":"b","name":"Savings"},{"id":"c","name":"savings"},
            {"id":"d","name":"Travel card","simplefin":{"id":"ACT-9"}},{"id":"e","name":"Old card","archived":true}]}""")
        assertEquals("a", bankAccountNamed(budget, "everyday account")?.getString("id"))
        assertNull(bankAccountNamed(budget, "Savings"))
        assertNull(bankAccountNamed(budget, "Travel card"))
        assertNull(bankAccountNamed(budget, "Old card"))
    }

    @Test fun aChoiceComesBeforeARuleAndARuleBeforePastPurchases() {
        val plain = JSONObject()
        val ruled = JSONObject().put("categoryId", "rule").put("subcategoryId", JSONObject.NULL)
        assertEquals("chosen" to "sub", Filing.of(ruled, suggestion(true), Filing.pick("chosen", "sub"), true).let { it.category to it.child })
        assertEquals("rule" to null, Filing.of(ruled, suggestion(true), null, true).let { it.category to it.child })
        assertEquals("past" to "sub", Filing.of(plain, suggestion(true, "sub"), null, true).let { it.category to it.child })
        // One that isn't sure is offered, never taken by itself; nor is a sure one once it's left without a category.
        val unsure = Filing.of(plain, suggestion(false), null, true)
        assertEquals("", unsure.category); assertEquals("past", unsure.offer?.category)
        assertEquals("past", Filing.of(plain, suggestion(true), Filing.pick(""), true).offer?.category)
        // Off, nothing is suggested; the payee's rule still counts.
        assertNull(Filing.of(plain, suggestion(false), null, false).offer)
        assertEquals(Filing.Origin.None, Filing.of(plain, suggestion(true), null, false).origin)
        assertEquals("rule", Filing.of(ruled, suggestion(true), null, false).category)
    }

    @Test fun oneEditForEachCategoryLeavesOutTheRest() {
        val edits = Filing.edits(listOf("a" to Filing(Filing.Origin.Chosen, "food"), "b" to Filing(Filing.Origin.History, "food"),
            "c" to Filing(Filing.Origin.Chosen, "food", "coffee"), "d" to Filing(Filing.Origin.None)))
        assertEquals(listOf("""["a","b"]""" to true, """["c"]""" to false), edits.map { it.getJSONArray("ids").toString() to it.isNull("subcategoryId") })
        assertTrue(edits.all { it.getBoolean("onlyUncategorized") && it.getString("value") == "food" && it.getString("operation") == "category" })
    }

    @Test fun aChoiceIsBoundToNewSpendingAndNeverMutatesThePreview() = runTest {
        val source = JSONObject("""{"id":"r","filing":{"suggestion":{"automatic":true,"categoryId":"c","subcategoryId":"sc"}}}""")
        val rows = listOf(BankReviewRow(source, emptyList(), "new", "m", emptySet()))
        suspend fun result(mode:String, action:String, picks:Map<Int,JSONObject> = emptyMap()) =
            bankReviewChoices(rows, mapOf(0 to action), false, mode, picks).getJSONObject(0).getJSONObject("row").optJSONObject("reviewedFiling")
        assertNull(result("rules","new"))
        assertEquals("sc",result("smart","new")?.getString("subcategoryId"))
        // A device that chose "Smart + Assistant" before it became a button keeps its suggestions.
        assertEquals("history",result("assistant","new")?.getString("source"))
        assertNull(result("smart","skip"))
        assertNull(result("smart","match:t"))
        assertEquals("other",result("smart","new",mapOf(0 to Filing.pick("other")))?.getString("categoryId"))
        assertTrue(result("smart","new",mapOf(0 to Filing.pick("")))!!.isNull("categoryId"))
        assertFalse(source.has("reviewedFiling"))
        source.getJSONObject("filing").getJSONObject("suggestion").put("automatic",false)
        assertNull(result("smart","new"))
    }
}
