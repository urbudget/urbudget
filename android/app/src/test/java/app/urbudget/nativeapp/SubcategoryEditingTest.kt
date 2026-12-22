package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.SplitDraft
import app.urbudget.nativeapp.ui.Unassigned
import app.urbudget.nativeapp.ui.bulkTakesChild
import app.urbudget.nativeapp.ui.childSpoken
import app.urbudget.nativeapp.ui.firstSplit
import app.urbudget.nativeapp.ui.singleLine
import app.urbudget.nativeapp.ui.splitLine
import app.urbudget.nativeapp.ui.survivingLine
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test

/**
 * Request 35 in Android's editors (A2, A8, A16, A20, A26): what the forms write for a line's
 * subcategory, what the register shows and what brief 08's filters match, on the shared budget
 * (shared/fixtures/subcategories.json): Food & Drinks has Groceries, Coffee and an archived Old label.
 */
class SubcategoryEditingTest {
    @Before fun english() = EnglishWords.install()

    private fun resource(name: String) = javaClass.classLoader!!.getResourceAsStream(name)!!.bufferedReader().use { it.readText() }
    private val fixture = JSONObject(resource("subcategories.json"))
    private val expected = JSONObject(resource("subcategories-expected.json"))
    private fun budget() = JSONObject(fixture.getJSONObject("budget").toString())
    private fun JSONArray.objectsIn() = (0 until length()).map { getJSONObject(it) }
    private val coffee get() = subcategoryPath("Food & Drinks", "Coffee")
    private fun tx(account: String = "cash", transfer: String? = null) = JSONObject().put("id", "t").put("accountId", account).put("transferAccountId", transfer ?: JSONObject.NULL)

    @Test fun pathsIsolateEachName() {
        assertEquals("⁨Food & Drinks⁩ › ⁨Coffee⁩", coffee)
    }

    @Test fun linesShowTheirPathWhileTheChildHolds() {
        val lines = fixture.getJSONObject("lines").getJSONObject("budget")
        val index = SubcategoryIndex.of(lines)
        val names = lines.getJSONArray("categories").objectsIn().associate { it.getString("id") to it.getString("name") }
        val transactions = lines.getJSONArray("transactions").objectsIn().associateBy { it.getString("id") }
        for (want in expected.getJSONObject("lines").getJSONArray("resolutions").objectsIn()) {
            val t = transactions.getValue(want.getString("transaction"))
            val line = t.getJSONArray("splits").getJSONObject(want.getInt("line"))
            val shown = index.lineName(t, line)
            if (want.getString("resolution") == "valid") {
                val path = want.getJSONArray("path")
                assertEquals(want.toString(), subcategoryPath(path.getString(0), path.getString(1)), shown)
            } else assertEquals(want.toString(), line.optString("categoryId").takeIf { !line.isNull("categoryId") }?.let { names[it] }, shown)
        }
        // Same-named children of one parent are told apart by their place.
        assertEquals(listOf("Snacks (2)", "snacks  (1)"), index.children("dining").map(index::displayName))
    }

    @Test fun selectorsMatchA4AsTheEngineDoes() {
        val b = budget().put("transactions", fixture.getJSONObject("cases").getJSONObject("A4").getJSONArray("transactions"))
        val index = SubcategoryIndex.of(b)
        for (want in expected.getJSONObject("cases").getJSONObject("A4").getJSONArray("selectors").objectsIn()) {
            val s = want.getJSONObject("selector")
            val selector = SubcategorySelector(s.getString("categoryId"),
                SubcategorySelector.Detail.valueOf(s.optString("detail", "all").replaceFirstChar { it.uppercase() }), s.optString("subcategoryId").ifBlank { null })
            val found = b.getJSONArray("transactions").objectsIn().flatMap { t ->
                t.getJSONArray("splits").objectsIn().mapIndexedNotNull { i, line -> "${t.getString("id")}:$i".takeIf { index.matches(t, line, selector) } }
            }
            assertEquals(s.toString(), want.getJSONArray("lines").objectsInStrings(), found)
        }
    }
    private fun JSONArray.objectsInStrings() = (0 until length()).map { getString(it) }

    /**
     * Review 5, A5-02 (section 10): a child found by a search is read with its path and its
     * category's Available, named as the category's; the figure is "Amount hidden" while amounts are
     * hidden, as the desktop's option reads. (Its selected state is the row's `selected` semantics.)
     */
    @Test fun aSearchedChildIsReadWithItsCategorysAvailable() {
        Money.configure(JSONObject().put("currency", "SAR"))
        try {
            assertEquals("$coffee, Available in Food & Drinks, ${Money.exact(12_000, "SAR")}", childSpoken(coffee, null, "Food & Drinks", 12_000, "SAR"))
            // Under its category (no search) the figure is the category row's: the child says its path and state alone.
            assertEquals("$coffee, Archived", childSpoken(coffee, "Archived", "Food & Drinks", null, "SAR"))
            AmountPrivacy.load(true)
            val hidden = childSpoken(coffee, null, "Food & Drinks", 12_000, "SAR")
            assertEquals("$coffee, Available in Food & Drinks, Amount hidden", hidden)
            assertFalse(hidden.contains("120"))
        } finally {
            AmountPrivacy.load(false)
        }
    }

    @Test fun whereAChildCanGoAndWhichAreOffered() {
        val b = budget()
        b.getJSONArray("accounts").put(JSONObject().put("id", "house").put("name", "House").put("kind", "tracking").put("openingBalance", 0).put("archived", false))
        val index = SubcategoryIndex(b)
        assertTrue(index.carries("cash", null))
        assertTrue(index.carries("cash", "house"))
        assertFalse(index.carries("house", null))
        assertFalse(index.carries("cash", "card"))
        assertEquals(listOf("sc-groceries", "sc-coffee"), index.activeChildren("food").map { it.id })
        assertEquals(emptyList<Subcategory>(), index.activeChildren("card-payment"))
    }

    @Test fun aChildIsSavedOnlyWhereItHoldsAndASuggestionOnlyWhileActive() {
        val index = SubcategoryIndex.of(budget())
        fun line(category: String, child: String) = JSONObject().put("categoryId", category).put("subcategoryId", child)
        assertEquals("sc-coffee", index.childToSave(tx(), line("food", "sc-coffee"), null))
        // A26: another category's child, or none where the line can't carry one.
        assertNull(index.childToSave(tx(), line("dining", "sc-coffee"), null))
        assertNull(index.childToSave(tx("cash", "card"), line("food", "sc-coffee"), null))
        // A8: an archived one isn't a new choice from a suggestion; the line's own stays as it was.
        assertNull(index.childToSave(tx(), line("food", "sc-old"), null, activeOnly = true))
        assertEquals("sc-old", index.childToSave(tx(), line("food", "sc-old"), line("food", "sc-old")))
        assertEquals("sc-gone", index.childToSave(tx(), line("food", "sc-gone"), line("food", "sc-gone")))
        assertNull(index.childToSave(tx(), line("food", "sc-gone"), line("dining", "sc-gone")))
    }

    @Test fun formsWriteTheChildChosenWithItsCategory() {
        val saved = JSONObject().put("id", "s1").put("categoryId", "food").put("subcategoryId", "sc-coffee").put("amount", -4000).put("bankImportIds", JSONArray(listOf("b1")))
        // A16: changing only the child keeps everything else of the line.
        val relabeled = singleLine(saved, "food", -4000, "sc-groceries")
        assertEquals("sc-groceries", relabeled.getString("subcategoryId"))
        assertEquals("s1", relabeled.getString("id"))
        assertEquals("b1", relabeled.getJSONArray("bankImportIds").getString(0))
        // The category alone clears it; another category clears the saved one; Unassigned never has one.
        assertFalse(singleLine(saved, "food", -4000, null).has("subcategoryId"))
        assertFalse(singleLine(saved, "dining", -4000).has("subcategoryId"))
        assertFalse(singleLine(saved, Unassigned, -4000, "sc-coffee").has("subcategoryId"))
        // Left as it was, the saved child stays.
        assertEquals("sc-coffee", singleLine(saved, "food", -4000).getString("subcategoryId"))
        // Splitting carries the chosen child to the first line; the new line starts without one; a line's own is written.
        val (first, second) = firstSplit(saved, "food", 4000, "sc-groceries")
        assertEquals("sc-groceries", splitLine(first, -1).getString("subcategoryId"))
        assertFalse(splitLine(second.copy(category = "food"), -1).has("subcategoryId"))
        assertEquals("sc-coffee", splitLine(second.copy(category = "food", subcategory = "sc-coffee"), -1).getString("subcategoryId"))
        assertFalse(splitLine(SplitDraft(saved, "dining", "40.00", "", subcategory = null), -1).has("subcategoryId"))
        // Collapsing back to one line keeps that line's child (PayeeChoices.collapsed), and its identity.
        val left = second.copy(category = "food", subcategory = "sc-coffee")
        val choice = PayeeChoices.collapsed(isNew = true, left.category, left.subcategory)
        assertEquals("sc-coffee", choice.subcategory)
        assertEquals("manual", choice.provenance)
        assertNull(survivingLine(listOf(left)))
        assertEquals("sc-coffee", singleLine(survivingLine(listOf(left)), choice.category, -4000, choice.subcategory).getString("subcategoryId"))
    }

    @Test fun aSavedTransactionOpensWithItsOwnChild() {
        val opened = PayeeChoices.opening(isNew = false, splits = 1, own = "food", ownChild = "sc-old")
        assertEquals("existing", opened.provenance)
        assertEquals("sc-old", opened.subcategory)
        assertNull(PayeeChoices.opening(isNew = false, splits = 2, own = "food", ownChild = "sc-old").subcategory)
        assertEquals("sc-coffee", PayeeChoices.collapsed(isNew = false, "food", "sc-coffee").subcategory)
        // B04: a child chosen by hand survives a payee edit.
        val manual = PayeeChoices.picked("food", "sc-groceries")
        assertEquals(manual, PayeeChoices.committed(manual, "k", null))
    }

    @Test fun bulkOffersChildrenOnlyWhenEveryEntryCanTakeOne() {
        val b = budget().put("transactions", fixture.getJSONObject("cases").getJSONObject("A4").getJSONArray("transactions"))
        assertTrue(bulkTakesChild(b, setOf("a4-cash", "a4-refund")))
        // a4-receipt has two lines: bulk categorizing can't take it, with or without a child.
        assertFalse(bulkTakesChild(b, setOf("a4-cash", "a4-receipt")))
        assertFalse(bulkTakesChild(b, emptySet()))
    }
}
