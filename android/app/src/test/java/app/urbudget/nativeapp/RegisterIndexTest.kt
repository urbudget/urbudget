package app.urbudget.nativeapp

import app.urbudget.nativeapp.ui.PreviewJobs
import kotlinx.coroutines.Job
import kotlinx.coroutines.test.runTest
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class RegisterIndexTest {
    @Test fun preparedRowsKeepTransferSidesAndOrderEachAccountsOwn() = runTest {
        val budget = JSONObject("""{"accounts":[{"id":"cash","name":"Checking"},{"id":"savings","name":"Savings"}],
            "categories":[{"id":"food","name":"Groceries"}],"transactions":[
            {"id":"transfer","date":"2026-10-15","accountId":"cash","transferAccountId":"savings","amount":-10000,"payee":"Move","status":"cleared","transferStatus":"uncleared","splits":[],"flag":"red","transferSource":{"flag_color":"blue","memo":"Rainyday"}},
            {"id":"split","date":"2026-10-16","accountId":"cash","amount":-5000,"payee":"Market","memo":"Weekend","status":"uncleared","approved":false,"flag":"blue","splits":[
            {"amount":-3000,"categoryId":"food"},{"amount":-2000,"categoryId":null,"transferAccountId":"savings","transferStatus":"reconciled","transferSource":{"flag_color":"orange","memo":"Vault"}}]},
            {"id":"other","date":"2026-10-17","accountId":"cash","amount":-100,"payee":"Kiosk","splits":[{"amount":-100,"categoryId":"food"}]}]}""")
        val before = budget.toString()
        val index = RegisterIndex.build(budget)
        // Savings' own: by what each moved into it, the smallest first.
        assertEquals(listOf("split", "transfer"), index.select(null, "savings", "amount").map { it.id })
        assertEquals(listOf("other", "split", "transfer"), index.select(null, "", "newest").map { it.id })
        assertEquals(listOf("transfer"), index.select(setOf("transfer", "other"), "savings", "newest").map { it.id })
        assertEquals(1, index.awaitingApproval("savings"))
        val transfer = index.entry("transfer")!!
        assertEquals(RegisterIndex.Side("Rainyday", "blue"), transfer.side("savings"))
        assertEquals(RegisterIndex.Side("", "red"), transfer.side("cash"))
        assertEquals(listOf("uncleared"), transfer.accountStatuses["savings"])
        val split = index.entry("split")!!
        assertEquals(RegisterIndex.Side("Vault", "orange"), split.side("savings"))
        assertEquals(2000L, split.amountFor("savings"))
        assertEquals(listOf("reconciled"), split.accountStatuses["savings"])
        assertNull(index.entry("gone"))
        assertEquals("Preparing and reading must not mutate a published snapshot", before, budget.toString())
    }

    @Test fun theLinesThatNeedACategoryAreTheEngines() = runTest {
        // The engine's set read with no day limit: a line dated later with no category needs one too.
        val budget = JSONObject("""{"accounts":[{"id":"cash","name":"Checking","kind":"cash"}],"categories":[{"id":"food","name":"Groceries"}],"transactions":[
            {"id":"stale","date":"2026-10-15","accountId":"cash","amount":-500,"payee":"Shop","splits":[{"amount":-500,"categoryId":"food","unassigned":true}]},
            {"id":"later","date":"2999-01-01","accountId":"cash","amount":-500,"payee":"Shop","splits":[{"amount":-200,"categoryId":"food"},{"amount":-300,"categoryId":null}]}]}""")
        val read = Uncategorized.Counts.of(JSONObject("""{"asOfDate":"${RegisterIndex.NEEDS_ALL_DAYS}","count":1,"amount":300,"byAccount":{"cash":1},"transactions":[
            {"transactionId":"later","date":"2999-01-01","accountId":"cash","budgetAccountIds":["cash"],"amount":300,"lines":[{"ordinal":1,"lineKey":"later:1","accountId":"cash","amount":300}]}]}"""))
        val index = RegisterIndex.build(budget, needs = read)
        assertTrue(index.entry("stale")!!.needsCategory.isEmpty())
        assertEquals(setOf(1), index.entry("later")!!.needsCategory)
        // Unread, nothing is marked: never a rule of its own.
        val unmarked = RegisterIndex.build(budget, previous = index)
        assertTrue(unmarked.entry("later")!!.needsCategory.isEmpty())
        assertSame(index.entry("stale"), unmarked.entry("stale"))
        assertNotSame(index.entry("later"), unmarked.entry("later"))
    }

    @Test fun patchReusesOnlyTheUnchangedRecordsEvenWhenTheirPositionsMove() = runTest {
        val budget = JSONObject("""{"transactions":[
            {"id":"first","accountId":"cash","amount":-5},{"id":"second","accountId":"cash","amount":-7}]}""")
        val old = RegisterIndex.build(budget)
        val changed = JSONObject("""{"transactions":[{"id":"first","accountId":"cash","amount":-9}]}""")
        val moved = budget.getJSONArray("transactions").getJSONObject(1)
        val next = JSONObject().put("transactions", org.json.JSONArray().put(moved).put(changed.getJSONArray("transactions").getJSONObject(0)))
        val index = RegisterIndex.build(next, previous = old)
        assertSame(old.entry("second"), index.entry("second"))
        assertEquals(-5L, old.entry("first")!!.amount)
        assertEquals(-9L, index.entry("first")!!.amount)
        assertEquals(listOf("second", "first"), index.select(null, "", "newest").map { it.id })
    }

    @Test fun indexIsRebuiltForNewBudgetWithoutChangingItsPreviousSnapshot() = runTest {
        val source = JSONObject("""{"accounts":[],"categories":[],"transactions":[{"id":"a","date":"2026-10-01","accountId":"cash","amount":10,"payee":"Before"}]}""")
        val first = RegisterIndex.build(source)
        val changed = JSONObject(source.toString()).also { it.getJSONArray("transactions").getJSONObject(0).put("payee", "After") }
        val second = RegisterIndex.build(changed)
        assertEquals("before", first.entry("a")!!.payeeOrder)
        assertEquals("after", second.entry("a")!!.payeeOrder)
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

    @Test fun jsonNullOptionalValuesRemainEmptyForSort() = runTest {
        val budget = JSONObject("""{"accounts":[],"categories":[],"transactions":[
            {"id":"empty","accountId":"cash","date":"2026-10-01","amount":1,"payee":null,"memo":null,"createdAt":null},
            {"id":"dated","accountId":"cash","date":"2026-10-01","amount":1,"payee":"Shop","createdAt":"2026-10-01T12:00:00Z"}]}""")
        val index = RegisterIndex.build(budget)
        assertEquals("", index.entry("empty")!!.payeeOrder)
        assertEquals(RegisterIndex.Side("", ""), index.entry("empty")!!.primary)
        assertEquals(listOf("dated", "empty"), index.select(null, "", "newest").map { it.id })
    }
}
