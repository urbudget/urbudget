package app.urbudget.nativeapp

import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.test.runTest
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDate

/**
 * The usual's widget adds a purchase with no screen open, and Undo takes it out again
 * (docs/plans/2026-12-02-widgets.md §8.4). The real engine is exercised by instrumentation; this
 * one only keeps what `saveTransaction` is given and takes out what a `bulk` delete names, so the
 * test is of what's asked of it, what's stored, and when nothing may be added at all.
 */
class UsualPurchasesTest {
    @org.junit.Before fun english() = EnglishWords.install()

    /** What the engine was last asked to save, and through which day. */
    private var asked: JSONObject? = null
    /** What The usual's subcategory check was asked, the subcategory the engine says still holds, and whether the read fails. */
    private val childAsked = mutableListOf<JSONObject>()
    private var holds: String? = null
    private var childFails = false
    private val engine = BudgetEngine { text ->
        val request = JSONObject(text)
        if (request.getString("method") == "widgetUsualChild" && childFails) return@BudgetEngine JSONObject().put("ok", false).put("error", "Read failed").toString()
        val value: Any = when (request.getString("method")) {
            "widgetUsualChild" -> {
                val params = request.getJSONObject("params").also(childAsked::add)
                JSONObject().put("subcategoryId", holds?.takeIf { it == params.optString("subcategoryId") } ?: JSONObject.NULL)
            }
            "saveTransaction" -> {
                asked = request.getJSONObject("params")
                val budget = request.getJSONObject("budget")
                val transaction = asked!!.getJSONObject("transaction")
                val kept = budget.records("transactions").filter { it.optString("id") != transaction.optString("id") }
                budget.put("transactions", JSONArray(kept + transaction))
            }
            // Undo's delete: the engine's `bulk` delete of the ids it's given.
            "workflow" -> {
                val action = request.getJSONObject("params").getJSONObject("action")
                val ids = action.getJSONArray("ids").let { list -> (0 until list.length()).map(list::getString).toSet() }
                assertEquals("bulk" to "delete", action.getString("type") to action.getString("operation"))
                val budget = request.getJSONObject("budget")
                budget.put("transactions", JSONArray(budget.records("transactions").filter { it.optString("id") !in ids }))
            }
            "validate" -> JSONObject.NULL
            else -> JSONObject()
        }
        JSONObject().put("ok", true).put("value", value).toString()
    }

    private val today = LocalDate.parse("2026-12-06")
    private fun store(saved: String?) = MemoryBudgetStore(saved, engine)
    private fun repository(storage: MemoryBudgetStore) = BudgetRepository(storage, engine, "2026-12")
    private fun stored(storage: MemoryBudgetStore) = JSONObject(storage.saved!!).records("transactions")

    @Test fun aTapAddsThePurchaseAsTheEditorWouldSaveIt() = runTest {
        val storage = store(BUDGET)
        val id = UsualPurchases.add(repository(storage), "Corner Café", 475, "checking", "coffee", today, id = "new")
        assertEquals("new", id)
        // Through the engine's own save, with the record the editor builds: money out, today, uncleared, all of it in one category.
        val transaction = asked!!.getJSONObject("transaction")
        assertEquals(today.toString(), transaction.getString("date"))
        assertEquals("Corner Café", transaction.getString("payee"))
        assertEquals(-475, transaction.getLong("amount"))
        assertEquals("checking", transaction.getString("accountId"))
        assertEquals("uncleared", transaction.getString("status"))
        assertTrue(transaction.getBoolean("approved"))
        assertTrue(transaction.isNull("transferAccountId"))
        val splits = transaction.getJSONArray("splits")
        assertEquals(1, splits.length())
        assertEquals("coffee", splits.getJSONObject(0).getString("categoryId"))
        assertEquals(-475, splits.getJSONObject(0).getLong("amount"))
        assertFalse(splits.getJSONObject(0).getBoolean("unassigned"))
        assertTrue(asked!!.has("through"))
        // It's in the store, beside what was there.
        assertEquals(listOf("old", "new"), stored(storage).map { it.getString("id") })
    }

    /** A22: the subcategory the widget showed is saved only while the engine says the payee's own rule still gives it. */
    @Test fun aUsualKeepsItsSubcategoryOnlyWhileItStillHolds() = runTest {
        val storage = store(BUDGET)
        fun child() = asked!!.getJSONObject("transaction").getJSONArray("splits").getJSONObject(0).let { if (it.has("subcategoryId")) it.getString("subcategoryId") else null }
        holds = "sc-beans"
        assertEquals("a", UsualPurchases.add(repository(storage), "Corner Café", 475, "checking", "coffee", today, id = "a", subcategoryId = "sc-beans"))
        assertEquals("sc-beans", child())
        val question = childAsked.single()
        assertEquals(listOf("Corner Café", "coffee", "checking", "sc-beans"), listOf("payee", "categoryId", "accountId", "subcategoryId").map(question::getString))
        // Changed or archived since the widget was drawn: the category alone, never another subcategory.
        holds = "sc-ground"
        assertEquals("b", UsualPurchases.add(repository(storage), "Corner Café", 475, "checking", "coffee", today, id = "b", subcategoryId = "sc-beans"))
        assertNull(child())
        // Shown without one: the engine isn't asked, and none is saved.
        assertEquals("c", UsualPurchases.add(repository(storage), "Corner Café", 475, "checking", "coffee", today, id = "c"))
        assertNull(child())
        assertEquals(2, childAsked.size)
        // A check that fails saves the category alone too.
        childFails = true
        assertEquals("d", UsualPurchases.add(repository(storage), "Corner Café", 475, "checking", "coffee", today, id = "d", subcategoryId = "sc-beans"))
        assertNull(child())
        // A tap carries it the same way.
        childFails = false
        holds = "sc-beans"
        assertTrue(UsualPurchases.tap(repository(storage), "Corner Café", 480, "checking", "coffee", today, subcategoryId = "sc-beans") { 400_000L } is UsualPurchases.Tap.Added)
        assertEquals("sc-beans", child())
        assertEquals(listOf("old", "a", "b", "c", "d"), stored(storage).map { it.getString("id") }.take(5))
    }

    @Test fun theRecordCarriesASubcategoryOnlyWhenGivenOne() {
        val plain = UsualPurchases.record("x", "Corner Café", 475, "checking", "coffee", today).getJSONArray("splits").getJSONObject(0)
        assertFalse(plain.has("subcategoryId"))
        val child = UsualPurchases.record("x", "Corner Café", 475, "checking", "coffee", today, "sc-beans").getJSONArray("splits").getJSONObject(0)
        assertEquals("sc-beans", child.getString("subcategoryId"))
        assertEquals("coffee", child.getString("categoryId"))
    }

    @Test fun undoTakesOutThatOneTransaction() = runTest {
        val storage = store(BUDGET)
        val repository = repository(storage)
        val id = UsualPurchases.add(repository, "Corner Café", 475, "checking", "coffee", today)
        assertNotNull(id)
        assertEquals(2, stored(storage).size)
        assertTrue(UsualPurchases.remove(repository, id!!))
        assertEquals(listOf("old"), stored(storage).map { it.getString("id") })
        // A second Undo, or one for a transaction deleted in the app since, changes nothing.
        assertFalse(UsualPurchases.remove(repository, id))
        assertEquals(listOf("old"), stored(storage).map { it.getString("id") })
    }

    @Test fun undoWorksFromAnotherCopyOfTheStore() = runTest {
        // The widget's Undo may run in a process started for it, after the one that added the purchase is gone.
        val storage = store(BUDGET)
        val id = UsualPurchases.add(repository(storage), "Corner Café", 475, "checking", "coffee", today)!!
        assertTrue(UsualPurchases.remove(repository(storage), id))
        assertEquals(listOf("old"), stored(storage).map { it.getString("id") })
    }

    @Test fun theSameUsualTappedAgainAtOnceIsAddedOnce() = runTest {
        val storage = store(BUDGET)
        val repository = repository(storage)
        var clock = 10_000L
        suspend fun tap(payee: String = "Bakery", amount: Long = 650) = UsualPurchases.tap(repository, payee, amount, "checking", "coffee", today) { clock }
        val first = tap()
        assertTrue(first is UsualPurchases.Tap.Added)
        // Tapped again before the widget could say "Added": the first tap again, not a second purchase.
        assertEquals(UsualPurchases.Tap.Repeated, tap())
        clock += UsualPurchases.AGAIN - 1
        assertEquals(UsualPurchases.Tap.Repeated, tap())
        assertEquals(2, stored(storage).size)
        // Another usual, or the same one for another amount, is its own purchase however soon.
        assertTrue(tap(amount = 700) is UsualPurchases.Tap.Added)
        assertTrue(tap(payee = "Bus") is UsualPurchases.Tap.Added)
        assertEquals(4, stored(storage).size)
    }

    @Test fun theSameUsualAfterTwoSecondsIsASecondPurchaseAndUndoTakesOutOnlyTheLast() = runTest {
        val storage = store(BUDGET)
        val repository = repository(storage)
        var clock = 50_000L
        suspend fun tap() = UsualPurchases.tap(repository, "Kiosk", 300, "checking", "coffee", today) { clock }
        val first = (tap() as UsualPurchases.Tap.Added).id
        clock += UsualPurchases.AGAIN + 1
        val second = (tap() as UsualPurchases.Tap.Added).id
        assertEquals(listOf("old", first, second), stored(storage).map { it.getString("id") })
        assertTrue(UsualPurchases.undo(repository, second))
        assertEquals(listOf("old", first), stored(storage).map { it.getString("id") })
        // Undone, it can be added again at once: that's a purchase meant, not the first tap again.
        assertTrue(tap() is UsualPurchases.Tap.Added)
        assertEquals(3, stored(storage).size)
    }

    @Test fun theTimeIsTakenWhenTheSaveFinishesNotAtTheTap() = runTest {
        var clock = 90_000L
        // A save that takes five seconds, as when the app had to start for it.
        val slowEngine = BudgetEngine { text -> if (JSONObject(text).getString("method") == "saveTransaction") clock += 5_000; engine.invoke(text) }
        val storage = MemoryBudgetStore(BUDGET, slowEngine)
        val slow = BudgetRepository(storage, slowEngine, "2026-12")
        suspend fun tap() = UsualPurchases.tap(slow, "Slow Stop", 900, "checking", "coffee", today) { clock }
        assertTrue(tap() is UsualPurchases.Tap.Added)
        // The second tap, made while the first was still saving, comes in its turn just after: it isn't a second purchase.
        clock += 1_000
        assertEquals(UsualPurchases.Tap.Repeated, tap())
        assertEquals(2, stored(storage).size)
    }

    @Test fun tapsAreCarriedOutOneAtATime() = runTest {
        val storage = store(BUDGET)
        val repository = repository(storage)
        val taps = (1..5).map { async { UsualPurchases.tap(repository, "Queue", 125, "checking", "coffee", today) { 200_000L } } }.awaitAll()
        assertEquals(1, taps.count { it is UsualPurchases.Tap.Added })
        assertEquals(4, taps.count { it == UsualPurchases.Tap.Repeated })
        assertEquals(2, stored(storage).size)
    }

    @Test fun aUsualThatCantBeAddedIsTriedAgainEachTap() = runTest {
        val storage = store(BUDGET)
        val repository = repository(storage)
        assertEquals(UsualPurchases.Tap.Failed, UsualPurchases.tap(repository, "Gone", 475, "closed", "coffee", today) { 300_000L })
        assertEquals(UsualPurchases.Tap.Failed, UsualPurchases.tap(repository, "Gone", 475, "closed", "coffee", today) { 300_000L })
        assertEquals(BUDGET, storage.saved)
    }

    @Test fun nothingIsAddedWhenItsAccountOrCategoryHasGone() = runTest {
        val storage = store(BUDGET)
        val repository = repository(storage)
        assertNull(UsualPurchases.add(repository, "Corner Café", 475, "closed", "coffee", today))
        assertNull(UsualPurchases.add(repository, "Corner Café", 475, "gone", "coffee", today))
        assertNull(UsualPurchases.add(repository, "Corner Café", 475, "checking", "hidden", today))
        assertNull(UsualPurchases.add(repository, "Corner Café", 475, "checking", "gone", today))
        assertNull(UsualPurchases.add(repository, "", 475, "checking", "coffee", today))
        assertNull(UsualPurchases.add(repository, "Corner Café", 0, "checking", "coffee", today))
        assertNull(asked)
        assertEquals(BUDGET, storage.saved)
    }

    @Test fun nothingIsAddedWithNoBudgetOpen() = runTest {
        val storage = store(null)
        assertNull(UsualPurchases.add(repository(storage), "Corner Café", 475, "checking", "coffee", today))
        assertFalse(UsualPurchases.remove(repository(storage), "new"))
        assertNull(asked)
        assertNull(storage.saved)
    }

    private companion object {
        const val BUDGET = """{"schemaVersion":2,"name":"Home","currency":"USD","accounts":[{"id":"checking","name":"Checking"},{"id":"closed","name":"Old","archived":true}],"categories":[{"id":"coffee","name":"Coffee"},{"id":"hidden","name":"Hidden","hidden":true}],"assignments":[],"transactions":[{"id":"old","date":"2026-12-01","accountId":"checking","payee":"Rent","amount":-100000}]}"""
    }
}
