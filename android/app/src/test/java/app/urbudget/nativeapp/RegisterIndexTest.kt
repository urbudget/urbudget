package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.PreviewJobs
import kotlinx.coroutines.Job
import kotlinx.coroutines.test.runTest
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class RegisterIndexTest {
    @Test fun preparedFiltersPreserveTransferSidesSplitCategoriesAndSearch() = runTest {
        val budget = JSONObject("""{"accounts":[{"id":"cash","name":"Checking"},{"id":"savings","name":"Savings"}],
            "categories":[{"id":"food","name":"Groceries"}],"transactions":[
            {"id":"transfer","date":"2026-10-15","accountId":"cash","transferAccountId":"savings","amount":-10000,"payee":"Move","status":"cleared","transferStatus":"uncleared","splits":[],"flag":"red","transferSource":{"flag_color":"blue","memo":"Rainyday"}},
            {"id":"split","date":"2026-10-16","accountId":"cash","amount":-5000,"payee":"Market","memo":"Weekend","status":"uncleared","approved":false,"flag":"blue","splits":[
            {"amount":-3000,"categoryId":"food"},{"amount":-2000,"categoryId":null,"transferAccountId":"savings","transferStatus":"reconciled","transferSource":{"flag_color":"orange","memo":"Vault"}}]}]}""")
        val before = budget.toString()
        val index = RegisterIndex.build(budget)
        assertEquals(listOf("split", "transfer"), index.matching(RegisterIndex.Filter(account = "savings", minimum = 1000, order = "amount")).map { it.id })
        assertEquals(listOf("transfer"), index.matching(RegisterIndex.Filter(account = "savings", status = "uncleared")).map { it.id })
        assertEquals(listOf("split"), index.matching(RegisterIndex.Filter(category = "food", flag = "blue", search = "groceries", status = "approval")).map { it.id })
        assertEquals(listOf("split"), index.matching(RegisterIndex.Filter(search = "weekend", from = "2026-10-16", through = "2026-10-16")).map { it.id })
        suspend fun savings(flag: String = "", search: String = "") =
            index.matching(RegisterIndex.Filter(account = "savings", flag = flag, search = search)).map { it.id }
        assertEquals(listOf("transfer"), savings("blue", "Rainyday"))
        assertTrue(savings("red").isEmpty())
        assertEquals(listOf("split"), savings("orange", "Vault 20.00"))
        assertTrue(savings(search = "50.00").isEmpty())
        assertEquals(listOf("split"), index.matching(RegisterIndex.Filter(search = "50.00")).map { it.id })
        assertTrue(index.matching(RegisterIndex.Filter(invalidAmount = true)).isEmpty())
        assertEquals("Preparing and filtering must not mutate a published snapshot", before, budget.toString())
    }

    @Test fun aCategoryWinsOverAStaleMarkAndLaterSpendingNeedsOne() = runTest {
        // Categorized after being left to Unassigned by an older build: Groceries, not Unassigned. Dated
        // later with no category, it needs one, as the engine and the desktop say.
        val budget = JSONObject("""{"accounts":[{"id":"cash","name":"Checking","kind":"cash"}],"categories":[{"id":"food","name":"Groceries"}],"transactions":[
            {"id":"stale","date":"2026-10-15","accountId":"cash","amount":-500,"payee":"Shop","splits":[{"amount":-500,"categoryId":"food","unassigned":true}]},
            {"id":"later","date":"2999-01-01","accountId":"cash","amount":-500,"payee":"Shop","splits":[{"amount":-500,"categoryId":null}]}]}""")
        val index = RegisterIndex.build(budget)
        assertEquals(listOf("stale"), index.matching(RegisterIndex.Filter(category = "food")).map { it.id })
        assertTrue(index.matching(RegisterIndex.Filter(category = "__rta")).isEmpty())
        assertEquals(listOf("later"), index.matching(RegisterIndex.Filter(category = "__none")).map { it.id })
    }

    @Test fun indexIsRebuiltForNewBudgetWithoutChangingItsPreviousSnapshot() = runTest {
        val source = JSONObject("""{"accounts":[],"categories":[],"transactions":[{"id":"a","date":"2026-10-01","accountId":"cash","amount":10,"payee":"Before"}]}""")
        val first = RegisterIndex.build(source)
        val changed = JSONObject(source.toString()).also { it.getJSONArray("transactions").getJSONObject(0).put("payee", "After") }
        val second = RegisterIndex.build(changed)
        assertEquals(1, first.matching(RegisterIndex.Filter(search = "before")).size)
        assertTrue(second.matching(RegisterIndex.Filter(search = "before")).isEmpty())
        assertEquals(1, second.matching(RegisterIndex.Filter(search = "after")).size)
        val oldScope = Any(); val newScope = Any()
        assertNull(ScopedResult(oldScope, first).forScope(newScope))
    }

    @Test fun obsoletePreviewGroupCancelsAllPendingWorkIncludingLateRegistrations() {
        val previews = PreviewJobs()
        val first = Job(); val second = Job()
        previews.track(first); previews.track(second); previews.cancel()
        assertTrue(first.isCancelled); assertTrue(second.isCancelled)
        val late = Job(); previews.track(late); assertTrue(late.isCancelled)
    }

    @Test fun jsonNullOptionalValuesRemainEmptyForSearchAndSort() = runTest {
        val budget = JSONObject("""{"accounts":[],"categories":[],"transactions":[
            {"id":"empty","accountId":"cash","date":"2026-10-01","amount":1,"payee":null,"memo":null,"createdAt":null},
            {"id":"dated","accountId":"cash","date":"2026-10-01","amount":1,"payee":"Shop","createdAt":"2026-10-01T12:00:00Z"}]}""")
        val index = RegisterIndex.build(budget)
        assertTrue(index.matching(RegisterIndex.Filter(search = "null")).isEmpty())
        assertEquals(listOf("dated", "empty"), index.matching(RegisterIndex.Filter()).map { it.id })
    }
}
