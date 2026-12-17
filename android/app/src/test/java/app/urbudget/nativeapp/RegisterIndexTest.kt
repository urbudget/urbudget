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

    @Test fun a7ACategoryAndItsChildMatchOnOneLineOnly() = runTest {
        val budget = JSONObject("""{"accounts":[{"id":"cash","name":"Cash"},{"id":"savings","name":"Savings"}],
            "categories":[{"id":"food","name":"Food"},{"id":"dining","name":"Dining"}],
            "subcategories":[{"id":"sc-groceries","categoryId":"food","name":"Groceries"},{"id":"sc-coffee","categoryId":"food","name":"Coffee"},
              {"id":"sc-dining-coffee","categoryId":"dining","name":"Coffee"}],
            "transactions":[
            {"id":"receipt","date":"2026-10-05","accountId":"cash","amount":-1500,"payee":"Market","status":"cleared","splits":[
              {"amount":-500,"categoryId":"food","subcategoryId":"sc-groceries"},{"amount":-500,"categoryId":"dining","subcategoryId":"sc-dining-coffee"},
              {"amount":-500,"categoryId":null,"transferAccountId":"savings"}]},
            {"id":"plain","date":"2026-10-06","accountId":"cash","amount":-1000,"payee":"Kiosk","status":"cleared","splits":[{"amount":-1000,"categoryId":"food"}]},
            {"id":"stale","date":"2026-10-07","accountId":"cash","amount":-700,"payee":"Bakery","status":"cleared","splits":[{"amount":-700,"categoryId":"food","subcategoryId":"sc-dining-coffee"}]}]}""")
        val index = RegisterIndex.build(budget)
        suspend fun ids(category: String, child: String) = index.matching(RegisterIndex.Filter(category = category, subcategory = child)).map { it.id }
        assertEquals(listOf("receipt"), ids("food", "sc-groceries"))
        assertEquals(listOf("receipt"), ids("dining", "sc-dining-coffee"))
        // Food's line has no Dining child, and Dining's line has no Groceries: each pair is one line's.
        assertTrue(ids("food", "sc-dining-coffee").isEmpty())
        assertTrue(ids("dining", "sc-groceries").isEmpty())
        assertTrue(ids("food", "sc-coffee").isEmpty())
        // Plain lines, and one whose child belongs to another category, which counts as the parent's own.
        assertEquals(listOf("stale", "plain"), ids("food", SubcategoryChoice.PLAIN))
        // A child with no category never widens to everything.
        assertTrue(ids("", "sc-groceries").isEmpty())
        // Search finds a line by its child's name.
        assertEquals(listOf("receipt"), index.matching(RegisterIndex.Filter(search = "groceries")).map { it.id })
    }

    /**
     * Request 57: where the shared matcher isn't asked (an engine without it), the register's own filter
     * finds money back by the words its labels say, in the app's language and in English, as the matcher
     * does on shared/fixtures/search-register.json: the dinner paid back in full and the hotel in part
     * say Reimbursed, the deposit that pays them Reimbursement.
     */
    @Test fun ownFilterFindsMoneyBackByItsLabelsWords() = runTest {
        val budget = JSONObject(java.io.File("../../shared/fixtures/search-register.json").readText()).getJSONObject("budget")
        val before = Words.source
        try {
            Words.source = German
            val index = RegisterIndex.build(budget)
            suspend fun ids(search: String) = index.matching(RegisterIndex.Filter(search = search)).map { it.id }.toSet()
            assertEquals(setOf("dinner", "hotel"), ids("Erstattet"))
            assertEquals(setOf("payback"), ids("Erstattung"))
            assertEquals(setOf("dinner", "hotel"), ids("reimbursed"))
            assertEquals(setOf("payback"), ids("Reimbursement"))
            assertEquals(setOf("dinner", "hotel", "payback"), ids("reimb"))
            assertEquals(setOf("dinner"), ids("bistro erstattet"))
            // On the Wallet's side too, and never a row that is neither.
            assertEquals(setOf("dinner", "hotel", "payback"), index.matching(RegisterIndex.Filter(account = "wallet", search = "erstatt")).map { it.id }.toSet())
            assertTrue(ids("reimb").none { it == "small" || it == "credit" })
        } finally {
            Words.source = before
        }
    }

    /** German's strings by the ids in R, formatted as Android formats them. */
    private object German : WordSource {
        private val file = StringFile.of("values-de")
        private val names: Map<Int, String> = Class.forName("${R::class.java.name}\$string").fields.associate { it.getInt(null) to it.name }
        override fun text(id: Int, args: Array<out Any>): String = String.format(java.util.Locale.ROOT, file.strings.getValue(names.getValue(id)), *args)
        override fun plural(id: Int, count: Int, args: Array<out Any>): String = error("no plurals here")
    }
}
